use pm::vault::{self, Entry};

fn main() -> anyhow::Result<()> {
    let path = std::path::Path::new("/tmp/demo.pm");
    let password = "demo-master-password-123";
    let _ = std::fs::remove_file(path);
    vault::create(path, password)?;
    let mut data = vault::load(path, password)?;
    let rows = [
        (
            "GitHub",
            "https://github.com",
            "octocat",
            "octocat@example.com",
            "gh-secret-123",
            "Work account. 2FA enabled; recovery codes in the safe.",
            "login",
            "Personal",
        ),
        (
            "Proton Mail",
            "https://mail.proton.me",
            "octocat@proton.me",
            "octocat@proton.me",
            "proton-secret-456",
            "Primary email and calendar.",
            "login",
            "Personal",
        ),
        (
            "Bank of Larbs",
            "https://bank.example.com",
            "sdm",
            "sdm@example.com",
            "bank-secret-789",
            "Call 555-0100 for support. Member since 2019.",
            "login",
            "Finance",
        ),
        (
            "Netflix",
            "https://netflix.com",
            "family@example.com",
            "",
            "netflix-secret-000",
            "Shared family plan.",
            "login",
            "Shared",
        ),
        (
            "Arch Wiki",
            "https://wiki.archlinux.org",
            "sdm",
            "",
            "wiki-secret-abc",
            "Reference notes for the laptop install.",
            "note",
            "Personal",
        ),
    ];
    for (name, url, username, email, secret, note, kind, vault_name) in rows {
        let mut entry = Entry::new_login(
            name.to_owned(),
            url.to_owned(),
            username.to_owned(),
            secret.to_owned(),
        );
        entry.email = email.to_owned();
        entry.note = note.to_owned();
        entry.kind = kind.to_owned();
        entry.vault = vault_name.to_owned();
        data.entries.push(entry);
    }
    vault::save(path, &data, password)?;
    println!("seeded {} entries", data.entries.len());
    Ok(())
}
