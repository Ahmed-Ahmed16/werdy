#![allow(clippy::expect_used)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use werdy_core::WerdyDay;
use werdy_store::{MemoryStore, OwnerData, PrayerMethod, Settings, Theme};

use super::{
    DataMode, close_modal, open_store, remember_focus, request_location_with_timeout,
    restore_focus, show_modal,
};
use crate::state::AppState;

wasm_bindgen_test_configure!(run_in_browser);

// Replace only the browser boundary, and restore it before yielding to other tests.
#[wasm_bindgen(inline_js = r#"
export class GeolocationStub {
    constructor() {
        this.geo = navigator.geolocation;
        this.original = Object.getOwnPropertyDescriptor(this.geo, 'getCurrentPosition');
        this.called = false;
        Object.defineProperty(this.geo, 'getCurrentPosition', {
            configurable: true,
            value: (success) => { this.called = true; this.success = success; }
        });
    }
    restore() {
        if (this.original) {
            Object.defineProperty(this.geo, 'getCurrentPosition', this.original);
        } else {
            delete this.geo.getCurrentPosition;
        }
    }
    answer() {
        this.success({ coords: { latitude: 51.51, longitude: -0.13 } });
    }
}
export function wait(ms) { return new Promise(resolve => setTimeout(resolve, ms)); }
"#)]
extern "C" {
    type GeolocationStub;
    #[wasm_bindgen(constructor)]
    fn new() -> GeolocationStub;
    #[wasm_bindgen(method)]
    fn restore(this: &GeolocationStub);
    #[wasm_bindgen(method)]
    fn answer(this: &GeolocationStub);
    #[wasm_bindgen(method, getter)]
    fn called(this: &GeolocationStub) -> bool;
    fn wait(ms: u32) -> js_sys::Promise;
}

#[wasm_bindgen_test]
async fn unanswered_geolocation_reports_error_after_timeout() {
    let request = Rc::new(RefCell::new(crate::state::LocationRequest::default()));
    let id = request.borrow_mut().start().expect("request starts");
    let errors = Rc::new(Cell::new(0));
    let failures = errors.clone();
    let pending = request.clone();
    let successes = Rc::new(Cell::new(0));
    let answers = successes.clone();
    let stub = GeolocationStub::new();
    request_location_with_timeout(
        5,
        move |_| answers.set(answers.get() + 1),
        move || {
            failures.set(failures.get() + 1);
            pending.borrow_mut().fail(id);
        },
    );
    stub.restore();
    assert!(stub.called());
    assert_eq!(errors.get(), 0);
    assert!(request.borrow().is_finding());

    JsFuture::from(wait(50))
        .await
        .expect("browser timer resolves");
    assert_eq!(errors.get(), 1);
    assert_eq!(successes.get(), 0);
    assert!(!request.borrow().is_finding());
    assert_eq!(request.borrow().error_key(), Some("location-error"));
}

#[wasm_bindgen_test]
async fn late_geolocation_preserves_chosen_city() {
    let state = Rc::new(RefCell::new(AppState::start(
        &MemoryStore::default(),
        WerdyDay::new(2026, 10, 28).expect("valid date"),
        Vec::new(),
    )));
    let id = state
        .borrow_mut()
        .location_request
        .start()
        .expect("request starts");
    let pending = state.clone();
    let accepted = Rc::new(Cell::new(None));
    let answer = accepted.clone();
    let stub = GeolocationStub::new();
    request_location_with_timeout(
        5,
        move |place| {
            answer.set(Some(
                pending
                    .borrow_mut()
                    .accept_location(id, place)
                    .expect("valid GPS"),
            ));
        },
        || {},
    );
    stub.restore();
    assert!(stub.called());
    let city = crate::location::cities()
        .expect("bundled cities")
        .into_iter()
        .find(|city| city.key == "cairo")
        .and_then(|city| city.location())
        .expect("Cairo exists");
    state.borrow_mut().location_request.cancel();
    state
        .borrow_mut()
        .set_location(city.clone())
        .expect("valid city");

    JsFuture::from(wait(1))
        .await
        .expect("browser timer resolves");
    stub.answer();
    assert_eq!(accepted.get(), Some(false));
    assert_eq!(state.borrow().data.settings.location, Some(city));
    assert_eq!(
        state.borrow().data.settings.prayer_method,
        PrayerMethod::EgyptianGeneralAuthority
    );
    assert_eq!(state.borrow().location_request.error_key(), None);
}

#[wasm_bindgen_test]
fn browser_store_round_trip() {
    let storage = web_sys::window()
        .expect("browser window")
        .local_storage()
        .expect("storage available")
        .expect("localStorage");
    for mode in [DataMode::Normal, DataMode::Demo] {
        let key = mode.key();
        let previous = storage.get_item(key).expect("read previous records");
        storage.remove_item(key).expect("empty test storage");
        let store = open_store(mode);
        let empty = store.load();
        let records = OwnerData {
            setup: werdy_store::SetupState {
                first_run_complete: true,
                ..Default::default()
            },
            settings: Settings {
                theme: Theme::Dark,
                ..Settings::default()
            },
            ..OwnerData::default()
        };
        let saved = store.save(&records);
        let raw = storage.get_item(key).expect("read saved JSON");
        let loaded = open_store(mode).load();
        match previous {
            Some(json) => storage
                .set_item(key, &json)
                .expect("restore previous records"),
            None => storage.remove_item(key).expect("remove test records"),
        }
        assert_eq!(empty, Ok(None));
        assert_eq!(saved, Ok(()));
        assert!(raw.is_some());
        assert_eq!(loaded, Ok(Some(records)));
    }
}

// A localStorage stand in that is full past a few hundred characters, with
// the real IndexedDB behind it (#542). Each run uses its own database.
#[wasm_bindgen(inline_js = r#"
export async function spill_round_trip() {
    const items = new Map();
    const local = {
        getItem: (key) => (items.has(key) ? items.get(key) : null),
        setItem(key, value) {
            if (value.length > 200) {
                const error = new Error("full");
                error.name = "QuotaExceededError";
                throw error;
            }
            items.set(key, String(value));
        },
        removeItem: (key) => items.delete(key),
    };
    const name = "werdy-test-" + Math.random().toString(36).slice(2);
    const kv = globalThis.werdySpillIndexedStore(indexedDB, name);
    const big = "x".repeat(10000);
    const first = globalThis.werdySpillCreate(local, kv);
    first.set("werdy.records", "small");
    first.set("werdy.records", big);
    await first.settled();
    if (items.has("werdy.records")) return "the old copy stayed after the move";
    if (!items.has("werdy.records.spilled")) return "no marker";
    const second = globalThis.werdySpillCreate(local, globalThis.werdySpillIndexedStore(indexedDB, name));
    await second.ready();
    if (second.get("werdy.records") !== big) return "the value did not load back";
    second.remove("werdy.records");
    await second.settled();
    const third = globalThis.werdySpillCreate(local, globalThis.werdySpillIndexedStore(indexedDB, name));
    await third.ready();
    if (third.get("werdy.records") !== null) return "the removed value came back";
    indexedDB.deleteDatabase(name);
    return "ok";
}
"#)]
extern "C" {
    fn spill_round_trip() -> js_sys::Promise;
}

#[wasm_bindgen_test]
async fn a_value_that_outgrows_local_storage_moves_to_indexeddb_and_back() {
    // Installs the spill script, as the app does on its first read.
    let _ = super::spill_get("werdy.not-a-key");
    let result = JsFuture::from(spill_round_trip())
        .await
        .expect("spill round trip ran");
    assert_eq!(result.as_string().as_deref(), Some("ok"));
}

/// Adds an element with an id to the page body.
fn add(document: &web_sys::Document, tag: &str, id: &str) -> web_sys::HtmlElement {
    let element = document
        .create_element(tag)
        .expect("create element")
        .dyn_into::<web_sys::HtmlElement>()
        .expect("an HTML element");
    element.set_id(id);
    document
        .body()
        .expect("page body")
        .append_child(&element)
        .expect("add element");
    element
}

fn focused_id(document: &web_sys::Document) -> String {
    document
        .active_element()
        .map(|element| element.id())
        .unwrap_or_default()
}

/// The badge moment is a modal: the page behind takes no focus while it is
/// open, and focus goes back to the opener, or to the fallback once the
/// opener has left the page.
#[wasm_bindgen_test]
fn a_modal_keeps_keys_inside_and_gives_focus_back() {
    let document = web_sys::window()
        .and_then(|window| window.document())
        .expect("document");
    let opener = add(&document, "button", "modal-test-opener");
    let fallback = add(&document, "div", "modal-test-fallback");
    fallback.set_tab_index(-1);
    let dialog = add(&document, "dialog", "modal-test-dialog");
    let close = document
        .create_element("button")
        .expect("create close button");
    close.set_id("modal-test-close");
    dialog.append_child(&close).expect("add close button");
    let dialog = dialog
        .dyn_into::<web_sys::HtmlDialogElement>()
        .expect("a dialog element");

    opener.focus().expect("focus opener");
    remember_focus();
    show_modal("modal-test-dialog");
    assert!(dialog.open(), "the dialog opened");
    assert!(dialog.matches(":modal").unwrap_or(false), "as a modal");
    let _ = opener.focus();
    assert_ne!(
        focused_id(&document),
        "modal-test-opener",
        "the page behind is inert"
    );

    close_modal("modal-test-dialog");
    restore_focus("modal-test-fallback");
    assert!(!dialog.open(), "the dialog closed");
    assert_eq!(focused_id(&document), "modal-test-opener");

    remember_focus();
    show_modal("modal-test-dialog");
    opener.remove();
    close_modal("modal-test-dialog");
    restore_focus("modal-test-fallback");
    assert_eq!(focused_id(&document), "modal-test-fallback");

    fallback.remove();
    dialog.remove();
}
