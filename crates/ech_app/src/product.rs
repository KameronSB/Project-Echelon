const DEVELOPMENT_NAME: &str = "Project Echelon";

pub(crate) const fn window_title() -> &'static str {
    DEVELOPMENT_NAME
}

#[cfg(test)]
mod tests {
    use super::window_title;

    #[test]
    fn uses_development_name_as_window_title() {
        assert_eq!(window_title(), "Project Echelon");
    }
}
