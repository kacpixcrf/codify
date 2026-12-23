pub mod en;

pub fn app_display_name() -> String {
    let mut chars = en::APP_NAME.chars();
    match chars.next() {
        Some(first) => {
            let mut out = String::with_capacity(en::APP_NAME.len());
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}
