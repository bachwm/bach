pub fn fits(monitors: &[Vec<String>], here: &[&str]) -> bool {
    let stands_for = |names: &Vec<String>| {
        here.iter()
            .filter(|monitor| names.iter().any(|name| name == *monitor))
            .count()
    };
    monitors.len() == here.len() && monitors.iter().all(|names| stands_for(names) == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(monitors: &[&[&str]]) -> Vec<Vec<String>> {
        monitors
            .iter()
            .map(|names| names.iter().map(|name| (*name).to_string()).collect())
            .collect()
    }

    #[test]
    fn a_set_fits_exactly_its_monitors_in_any_order() {
        let desk = set(&[&["dell"], &["panel"]]);
        assert!(fits(&desk, &["dell", "panel"]));
        assert!(fits(&desk, &["panel", "dell"]));
        assert!(!fits(&desk, &["panel"]));
        assert!(!fits(&desk, &["panel", "lg"]));
        assert!(!fits(&desk, &["panel", "dell", "lg"]));
        assert!(!fits(&desk, &[]));
    }

    #[test]
    fn a_name_for_several_monitors_stands_for_one_of_them() {
        let office = set(&[&["left", "right"], &["panel"]]);
        assert!(fits(&office, &["panel", "right"]));
        assert!(fits(&office, &["left", "panel"]));
        assert!(!fits(&office, &["left", "right"]));
        assert!(!fits(&office, &["left", "right", "panel"]));
    }

    #[test]
    fn two_monitors_that_bach_cannot_tell_apart_fit_no_set() {
        let twins = set(&[&["dell"], &["panel"]]);
        assert!(!fits(&twins, &["dell", "dell"]));
        assert!(!fits(&twins, &["dell", "dell", "panel"]));
    }
}
