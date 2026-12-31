//! Early versions kept their files under another name. This brings them along.

use std::fs;
use std::path::Path;

const OLD: &str = "local.brushwork";

/// `root` is where every program keeps its own folder, such as AppData. What can't be moved now,
/// because an old version still has it open, is tried again the next time.
pub fn bring_old(root: &Path) {
    let (from, to) = (root.join(OLD), root.join(super::APP));
    if from.is_dir() {
        merge(&from, &to);
    }
}

/// Never replaces anything. A file that is in both places stays in both.
fn merge(from: &Path, to: &Path) {
    if !to.exists() {
        if fs::rename(from, to).is_ok() {
            return;
        }
        if !from.is_dir() || fs::create_dir_all(to).is_err() {
            return;
        }
    }
    // The browser's own files only work together, so half of them is worse than none.
    if from.file_name().is_some_and(|n| n == "EBWebView") || !from.is_dir() || !to.is_dir() {
        return;
    }
    for entry in fs::read_dir(from).into_iter().flatten().flatten() {
        merge(&entry.path(), &to.join(entry.file_name()));
    }
    // Only works when it is empty.
    let _ = fs::remove_dir(from);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_files_come_along_and_nothing_is_replaced() {
        let root = std::env::temp_dir().join(format!("brushwork moved {}", std::process::id()));
        let write = |name: &str, text: &str| {
            let file = root.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        let read = |name: &str| fs::read_to_string(root.join(name)).ok();
        let new = |name: &str| format!("{}/{name}", crate::APP);
        bring_old(&root);
        write("local.brushwork/scripts/a.lua", "old a");
        write("local.brushwork/scripts/b.lua", "old b");
        write("local.brushwork/EBWebView/x", "old x");
        write(&new("scripts/a.lua"), "new a");
        write(&new("EBWebView/y"), "new y");
        bring_old(&root);
        assert_eq!(read(&new("scripts/a.lua")).unwrap(), "new a");
        assert_eq!(read(&new("scripts/b.lua")).unwrap(), "old b");
        assert_eq!(read("local.brushwork/scripts/a.lua").unwrap(), "old a");
        assert!(
            read(&new("EBWebView/x")).is_none() && read("local.brushwork/EBWebView/x").is_some()
        );
        // Without anything new it moves in one go.
        fs::remove_dir_all(root.join(crate::APP)).unwrap();
        bring_old(&root);
        assert!(!root.join(OLD).exists() && read(&new("scripts/a.lua")).unwrap() == "old a");
        fs::remove_dir_all(root).unwrap();
    }
}
