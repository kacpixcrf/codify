use std::path::Path;

pub fn get_base_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.to_string())
}

pub fn get_parent_dir(path: &str) -> String {
    Path::new(path)
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn join_path(parent: &str, name: &str) -> String {
    Path::new(parent).join(name).to_string_lossy().into_owned()
}

pub fn to_relative_path(root_path: Option<&str>, target_path: &str) -> String {
    let Some(root) = root_path else {
        return get_base_name(target_path);
    };
    if let Ok(relative) = Path::new(target_path).strip_prefix(Path::new(root)) {
        let rendered = relative.to_string_lossy().into_owned();
        if rendered.is_empty() {
            return ".".to_string();
        }
        return rendered;
    }
    target_path.to_string()
}

pub fn is_same_or_descendant_path(candidate: &str, ancestor: &str) -> bool {
    if candidate == ancestor {
        return true;
    }
    Path::new(candidate).starts_with(Path::new(ancestor))
}

pub fn replace_path_prefix(target: &str, old_prefix: &str, new_prefix: &str) -> String {
    if target == old_prefix {
        return new_prefix.to_string();
    }
    if let Ok(suffix) = Path::new(target).strip_prefix(Path::new(old_prefix)) {
        return Path::new(new_prefix)
            .join(suffix)
            .to_string_lossy()
            .into_owned();
    }
    target.to_string()
}

pub fn extract_file_stem(file_name: &str) -> (usize, usize) {
    match file_name.rfind('.') {
        Some(dot) if dot > 0 => (0, dot),
        _ => (0, file_name.len()),
    }
}
