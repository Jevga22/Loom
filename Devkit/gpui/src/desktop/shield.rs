use gpui::{App, Window};
use std::{cell::Cell, time::Duration};

/// How long a window stays shielded after its last protected view is gone, so
/// that the frames that still show the view have left the screen.
const LINGER: Duration = Duration::from_millis(250);

thread_local! {
    static SHIELD: Cell<Shield> = const { Cell::new(Shield { wanted: false, raised: false, lowering: 0 }) };
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shield {
    wanted: bool,
    raised: bool,
    lowering: u64,
}

#[derive(Debug, PartialEq)]
enum Step {
    Raise,
    Lower(u64),
}

impl Shield {
    fn want(&mut self, wanted: bool) -> Option<Step> {
        if self.wanted == wanted {
            return (wanted && !self.raised).then_some(Step::Raise);
        }
        self.wanted = wanted;
        self.lowering += 1;
        match (wanted, self.raised) {
            (true, false) => Some(Step::Raise),
            (false, true) => Some(Step::Lower(self.lowering)),
            _ => None,
        }
    }

    fn lowers(&mut self, ticket: u64) -> bool {
        let lowers = !self.wanted && self.raised && self.lowering == ticket;
        self.raised &= !lowers;
        lowers
    }
}

#[cfg(target_os = "windows")]
fn exclude(excluded: bool) -> bool {
    use winsafe::{EnumThreadWindows, GetCurrentThreadId, co};
    let (mut applied, mut failed) = (false, false);
    EnumThreadWindows(GetCurrentThreadId(), |window| {
        let done = if excluded {
            window.SetWindowDisplayAffinity(co::WDA::EXCLUDEFROMCAPTURE).or_else(|_| window.SetWindowDisplayAffinity(co::WDA::MONITOR)).is_ok()
        } else {
            window.SetWindowDisplayAffinity(co::WDA::NONE).is_ok()
        };
        if window.IsWindowVisible() {
            applied |= done;
            failed |= !done;
        }
        true
    })
    .ok();
    applied && !failed
}

#[cfg(not(target_os = "windows"))]
fn exclude(_: bool) -> bool {
    false
}

/// Applies the last request before the frame that made it is shown.
pub fn settle(window: &mut Window, cx: &mut App, wanted: bool) {
    let mut shield = SHIELD.get();
    let step = shield.want(wanted);
    match step {
        Some(Step::Raise) => shield.raised = exclude(true),
        Some(Step::Lower(ticket)) => window
            .spawn(cx, async move |cx| {
                cx.background_executor().timer(LINGER).await;
                let mut shield = SHIELD.get();
                if shield.lowers(ticket) {
                    exclude(false);
                    SHIELD.set(shield);
                }
            })
            .detach(),
        None => {}
    }
    SHIELD.set(shield);
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: Shield = Shield { wanted: false, raised: false, lowering: 0 };

    #[test]
    fn a_protected_view_raises_the_shield_once() {
        let mut shield = DOWN;
        assert_eq!(shield.want(false), None);
        assert_eq!(shield.want(true), Some(Step::Raise));
        shield.raised = true;
        assert_eq!(shield.want(true), None);
    }

    #[test]
    fn a_shield_that_did_not_rise_is_tried_again() {
        let mut shield = DOWN;
        assert_eq!(shield.want(true), Some(Step::Raise));
        assert_eq!(shield.want(true), Some(Step::Raise));
    }

    #[test]
    fn the_shield_stays_when_the_view_returns_in_time() {
        let mut shield = Shield { wanted: true, raised: true, lowering: 0 };
        let Some(Step::Lower(first)) = shield.want(false) else { panic!("no lowering") };
        assert_eq!(shield.want(true), None);
        assert!(!shield.lowers(first));
        let Some(Step::Lower(second)) = shield.want(false) else { panic!("no lowering") };
        assert!(!shield.lowers(first));
        assert!(shield.raised);
        assert!(shield.lowers(second));
        assert!(!shield.raised);
    }
}
