//! When the web sheet can offer reminders, and what the user still needs.

pub struct CardContext {
    pub is_today: bool,
    pub demo: bool,
    pub read_only: bool,
    pub vapid_configured: bool,
    pub enabled: bool,
    pub dismissed: bool,
    pub first_run_complete: bool,
    pub welcome: bool,
    pub supported: bool,
    pub permission_denied: bool,
    pub needs_home_screen: bool,
    pub signed_in: bool,
    pub saved_location: bool,
    /// The install banner is on screen. One helper card shows at a time.
    pub install_offered: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CardNeeds {
    pub sign_in: bool,
    pub location: bool,
    pub home_screen: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CardAction {
    SignIn,
    SaveLocation,
    Enable,
}

impl CardNeeds {
    pub fn action(self) -> Option<CardAction> {
        if self.home_screen {
            None
        } else if self.sign_in {
            Some(CardAction::SignIn)
        } else if self.location {
            Some(CardAction::SaveLocation)
        } else {
            Some(CardAction::Enable)
        }
    }
}

pub fn card_needs(context: CardContext) -> Option<CardNeeds> {
    if !context.is_today
        || context.demo
        || context.read_only
        || !context.vapid_configured
        || context.enabled
        || context.dismissed
        || !context.first_run_complete
        || context.welcome
        || context.install_offered
        || context.permission_denied
        || (!context.supported && !context.needs_home_screen)
    {
        return None;
    }
    Some(CardNeeds {
        sign_in: !context.signed_in,
        location: !context.saved_location,
        home_screen: context.needs_home_screen,
    })
}

pub fn should_backfill_dismissal(enabled: bool, dismissed: bool) -> bool {
    enabled && !dismissed
}

#[cfg(test)]
mod tests {
    use super::{CardAction, CardContext, CardNeeds, card_needs, should_backfill_dismissal};

    #[test]
    fn only_an_enabled_device_without_a_dismissal_needs_backfill() {
        for (enabled, dismissed, expected) in [
            (false, false, false),
            (false, true, false),
            (true, false, true),
            (true, true, false),
        ] {
            assert_eq!(
                should_backfill_dismissal(enabled, dismissed),
                expected,
                "enabled={enabled}, dismissed={dismissed}"
            );
        }
    }

    const READY: CardContext = CardContext {
        is_today: true,
        demo: false,
        read_only: false,
        vapid_configured: true,
        enabled: false,
        dismissed: false,
        first_run_complete: true,
        welcome: false,
        supported: true,
        permission_denied: false,
        needs_home_screen: false,
        signed_in: true,
        saved_location: true,
        install_offered: false,
    };

    #[test]
    fn the_card_stays_hidden_when_any_gate_blocks_it() {
        for (gate, context) in [
            (
                "past day",
                CardContext {
                    is_today: false,
                    ..READY
                },
            ),
            (
                "demo",
                CardContext {
                    demo: true,
                    ..READY
                },
            ),
            (
                "read only",
                CardContext {
                    read_only: true,
                    ..READY
                },
            ),
            (
                "missing VAPID",
                CardContext {
                    vapid_configured: false,
                    ..READY
                },
            ),
            (
                "enabled",
                CardContext {
                    enabled: true,
                    ..READY
                },
            ),
            (
                "dismissed",
                CardContext {
                    dismissed: true,
                    ..READY
                },
            ),
            (
                "first run",
                CardContext {
                    first_run_complete: false,
                    ..READY
                },
            ),
            (
                "welcome",
                CardContext {
                    welcome: true,
                    ..READY
                },
            ),
            (
                "unsupported",
                CardContext {
                    supported: false,
                    ..READY
                },
            ),
            (
                "install banner showing",
                CardContext {
                    install_offered: true,
                    ..READY
                },
            ),
            (
                "denied",
                CardContext {
                    permission_denied: true,
                    needs_home_screen: true,
                    ..READY
                },
            ),
        ] {
            assert_eq!(card_needs(context), None, "{gate}");
        }
    }

    #[test]
    fn the_card_lists_every_missing_need_and_offers_the_first_available_step() {
        for (context, needs, action) in [
            (READY, CardNeeds::default(), Some(CardAction::Enable)),
            (
                CardContext {
                    saved_location: false,
                    ..READY
                },
                CardNeeds {
                    location: true,
                    ..CardNeeds::default()
                },
                Some(CardAction::SaveLocation),
            ),
            (
                CardContext {
                    signed_in: false,
                    saved_location: false,
                    ..READY
                },
                CardNeeds {
                    sign_in: true,
                    location: true,
                    home_screen: false,
                },
                Some(CardAction::SignIn),
            ),
            (
                CardContext {
                    supported: false,
                    needs_home_screen: true,
                    signed_in: false,
                    saved_location: false,
                    ..READY
                },
                CardNeeds {
                    sign_in: true,
                    location: true,
                    home_screen: true,
                },
                None,
            ),
        ] {
            assert_eq!(card_needs(context), Some(needs));
            assert_eq!(needs.action(), action);
        }
    }
}
