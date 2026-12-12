#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Queued,
    Running,
    Blocked,
    Done,
}

pub trait Slot {
    fn lane(&self) -> &str;
    fn state(&self) -> State;
}

fn any<T: Slot>(list: &[T], lane: &str, states: &[State]) -> bool {
    list.iter().any(|s| s.lane() == lane && states.contains(&s.state()))
}

pub fn blocked<T: Slot>(list: &[T], lane: &str) -> bool {
    any(list, lane, &[State::Blocked])
}

pub fn busy<T: Slot>(list: &[T], lane: &str) -> bool {
    any(list, lane, &[State::Running, State::Blocked])
}

pub fn next<T: Slot>(list: &[T], lane: &str) -> Option<usize> {
    if busy(list, lane) {
        return None;
    }
    list.iter().position(|s| s.lane() == lane && s.state() == State::Queued)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Job(&'static str, State);

    impl Slot for Job {
        fn lane(&self) -> &str {
            self.0
        }

        fn state(&self) -> State {
            self.1
        }
    }

    #[test]
    fn one_job_runs_in_a_lane() {
        let list = [Job("brew", State::Running), Job("brew", State::Queued), Job("npm", State::Queued)];
        assert_eq!(next(&list, "brew"), None);
        assert_eq!(next(&list, "npm"), Some(2));
        let list = [Job("brew", State::Done), Job("brew", State::Queued), Job("brew", State::Queued)];
        assert_eq!(next(&list, "brew"), Some(1));
    }

    #[test]
    fn a_blocked_job_holds_its_lane() {
        let list = [Job("brew", State::Blocked), Job("brew", State::Queued)];
        assert!(blocked(&list, "brew") && busy(&list, "brew"));
        assert_eq!(next(&list, "brew"), None);
        assert!(!blocked(&list, "npm"));
    }
}
