//! Local agent protocol tests over a real Unix socket.

#![cfg(unix)]

use pm::{
    agent::{self, Request},
    generator::GeneratorOptions,
    vault::{self, Entry},
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

#[test]
fn agent_unlocks_lists_generates_and_locks() {
    let directory = tempfile::tempdir().unwrap();
    let vault_path = directory.path().join("vault.pm");
    let socket = directory.path().join("agent.sock");
    let password = "correct horse battery staple";

    vault::create(&vault_path, password).unwrap();
    let mut data = vault::load(&vault_path, password).unwrap();
    data.entries.push(Entry::new_login(
        "Example".to_owned(),
        "https://example.com".to_owned(),
        "alice".to_owned(),
        "secret".to_owned(),
    ));
    vault::save(&vault_path, &data, password).unwrap();

    let shutdown = Arc::new(AtomicBool::new(false));
    let server = {
        let shutdown = Arc::clone(&shutdown);
        let vault_path = vault_path.clone();
        let socket = socket.clone();
        std::thread::spawn(move || {
            agent::serve_at_until(&socket, vault_path, Duration::from_secs(30), shutdown).unwrap();
        })
    };
    for _ in 0..100 {
        if socket.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(50));

    let status = agent::try_request_at(&socket, &Request::Status)
        .unwrap()
        .expect("agent should be running");
    assert!(status.ok);
    assert_eq!(
        status.data.get("unlocked"),
        Some(&serde_json::Value::Bool(false))
    );

    let locked_list = agent::try_request_at(&socket, &Request::List)
        .unwrap()
        .unwrap();
    assert!(!locked_list.ok);
    assert!(locked_list.error.unwrap().contains("locked"));

    let wrong = agent::try_request_at(
        &socket,
        &Request::Unlock {
            password: "wrong password".to_owned(),
        },
    )
    .unwrap()
    .unwrap();
    assert!(!wrong.ok);

    // The failed unlock above arms the backoff; wait it out.
    std::thread::sleep(Duration::from_millis(1100));

    let unlock = agent::try_request_at(
        &socket,
        &Request::Unlock {
            password: password.to_owned(),
        },
    )
    .unwrap()
    .unwrap();
    assert!(unlock.ok);

    let list = agent::try_request_at(&socket, &Request::List)
        .unwrap()
        .unwrap();
    assert!(list.ok);
    let entries = list.entries().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "Example");
    assert_eq!(entries[0].username, "alice");

    let generate = agent::try_request_at(
        &socket,
        &Request::Generate {
            options: GeneratorOptions {
                length: 20,
                ..GeneratorOptions::default()
            },
            copy: false,
            clear_after: 0,
        },
    )
    .unwrap()
    .unwrap();
    assert!(generate.ok);
    let generated = generate
        .data
        .get("password")
        .and_then(serde_json::Value::as_str)
        .unwrap();
    assert_eq!(generated.chars().count(), 20);

    let lock = agent::try_request_at(&socket, &Request::Lock)
        .unwrap()
        .unwrap();
    assert!(lock.ok);
    let list_after_lock = agent::try_request_at(&socket, &Request::List)
        .unwrap()
        .unwrap();
    assert!(!list_after_lock.ok);

    shutdown.store(true, Ordering::Relaxed);
    server.join().unwrap();
}
