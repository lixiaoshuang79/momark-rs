use std::path::{Path, PathBuf};

pub(super) fn skill_dirs(home: &Path) -> Vec<PathBuf> {
    let support = home.join("Library/Application Support");
    let mut result = Vec::new();
    for (client, agent) in [("Doubao", ".doubao"), ("DoubaoWork", ".doubaowork")] {
        let client_dir = support.join(client);
        if client_dir.is_symlink() {
            continue;
        }
        let Ok(profiles) = std::fs::read_dir(client_dir) else {
            continue;
        };
        let mut candidates = profiles.flatten().filter_map(|profile| {
            let name = profile.file_name();
            let numbered = name
                .to_str()
                .and_then(|s| s.strip_prefix("Profile "))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if (name != "Default" && !numbered) || !profile.file_type().ok()?.is_dir() {
                return None;
            }
            let mut dir = profile.path();
            for part in [agent, "agent_mode", "workspace", ".user_skills"] {
                dir.push(part);
                if !dir.symlink_metadata().ok()?.is_dir() {
                    return None;
                }
            }
            Some(dir)
        });
        // Multiple initialized profiles may belong to different accounts.
        if let Some(dir) = candidates.next()
            && candidates.next().is_none()
        {
            result.push(dir);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_existing_user_skills_in_known_clients_and_profiles() {
        let home = std::env::temp_dir().join(format!("momark-doubao-{}", std::process::id()));
        fs::create_dir(&home).unwrap();
        assert!(skill_dirs(&home).is_empty());
        assert!(home.read_dir().unwrap().next().is_none());

        let support = home.join("Library/Application Support");
        let skills = |root: PathBuf| root.join("agent_mode/workspace/.user_skills");
        let mut expected = vec![
            skills(support.join("Doubao/Default/.doubao")),
            skills(support.join("DoubaoWork/Profile 1/.doubaowork")),
        ];
        for path in &expected {
            fs::create_dir_all(path).unwrap();
        }
        for root in [
            "Other/Default",
            "Doubao/Profile ",
            "Doubao/Profile 2x",
            "Doubao/Guest",
        ] {
            fs::create_dir_all(skills(support.join(root).join(".doubao"))).unwrap();
        }
        let missing = skills(support.join("Doubao/Profile 3/.doubao"));
        fs::create_dir_all(missing.with_file_name(".skills")).unwrap();
        let mut actual = skill_dirs(&home);
        actual.sort();
        expected.sort();
        assert_eq!(actual, expected);
        assert!(!missing.exists());
        fs::create_dir_all(missing).unwrap();
        assert_eq!(
            skill_dirs(&home),
            [skills(support.join("DoubaoWork/Profile 1/.doubaowork"))]
        );
        fs::remove_dir_all(home).unwrap();
    }
}
