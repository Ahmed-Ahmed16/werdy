use std::rc::Rc;

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{Report, logged_on_time};

use super::context::use_i18n;
use crate::state::AppState;

#[component]
pub(super) fn LoggedOnTime(report: Rc<Report>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let timing = logged_on_time(&state.read().data.records(), &report.days);
    let Some(percent) = timing.same_day_percent() else {
        return rsx! {};
    };

    let counts = i18n.t_with(
        "reports-on-time-counts",
        &[
            ("same", FluentValue::from(i18n.num(timing.same_day))),
            ("next", FluentValue::from(i18n.num(timing.next_day))),
            ("later", FluentValue::from(i18n.num(timing.two_or_more))),
        ],
    );

    rsx! {
        section { class: "report-block", aria_labelledby: "reports-on-time-title",
            h2 { class: "report-block-title", id: "reports-on-time-title", {i18n.t("reports-on-time-title")} }
            p { {i18n.t_with("reports-on-time-share", &[("percent", FluentValue::from(percent))])} }
            p { class: "report-muted",
                "{counts}"
                if timing.unknown > 0 {
                    " · "
                    {i18n.t_with("reports-on-time-unknown", &[("unknown", FluentValue::from(i18n.num(timing.unknown)))])}
                }
            }
            p { class: "report-muted", {i18n.t("reports-on-time-note")} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Texts;
    use crate::ui::context::Actions;
    use crate::ui::reports::ReportsScreen;
    use werdy_core::{Mark, MarkEntry, Period, WerdyDay};
    use werdy_store::{Digits, MemoryStore, Store};

    fn rendered(language: &'static str, entries: &'static [(u8, u8)]) -> String {
        #[component]
        #[allow(clippy::unwrap_used)]
        fn Harness(language: &'static str, entries: &'static [(u8, u8)]) -> Element {
            use_context_provider(|| Rc::new(Texts::load()));
            let state = use_signal(|| {
                let day = |number| WerdyDay::new(2026, 11, number).unwrap();
                let mut app = AppState::start(&MemoryStore::default(), day(20), Vec::new());
                app.data.settings.language = language.to_owned();
                if language == "ar" {
                    app.data.settings.digits = Digits::ArabicIndic;
                }
                app.toggle_set("quran").unwrap();
                let deed = app.data.deeds[0].id;
                for &(marked, entered) in entries {
                    app.data.marks.insert(
                        (deed, day(marked)),
                        MarkEntry::new(Mark::Done, day(entered)),
                    );
                }
                app.today = day(30);
                app.report_period = Period::Week;
                app
            });
            use_context_provider(|| state);
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            use_context_provider(|| Actions::new(state, store));
            rsx! { ReportsScreen {} }
        }

        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { language, entries });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn shows_entry_timing_after_days_in_the_report() {
        let html = rendered("en", &[(24, 24), (25, 26), (26, 25)]);
        let (_, after_days) = html.split_once("Days and months").unwrap();
        assert!(after_days.contains("Logged on time"));
        assert!(after_days.contains("50% of marks with known timing were logged on their own day"));
        assert!(
            after_days
                .contains("Same day: 1 · Next day: 1 · 2 days or more: 0 · Timing unknown: 1")
        );
    }

    #[test]
    fn hides_entry_timing_when_no_deeds_are_marked() {
        let html = rendered("en", &[]);
        assert!(html.contains("Days and months"));
        assert!(!html.contains("Logged on time"));
    }

    #[test]
    fn shows_the_timing_title_and_share_in_arabic() {
        let html = rendered("ar", &[(24, 24), (25, 26)]);
        assert!(html.contains("التسجيل في يومه"));
        assert!(html.contains("٥٠٪"));
    }
}
