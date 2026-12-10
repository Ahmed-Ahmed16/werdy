import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

const script = readFileSync(new URL("../src/ui/counter-input.js", import.meta.url), "utf8");

test("Arabic digits from typing and paste reach the number input as ASCII", () => {
    for (const source of ["beforeinput", "paste"]) {
        const listeners = {};
        const insertions = [];
        const input = { focus() {}, select() {}, addEventListener(kind, listener) { listeners[kind] = listener; } };
        vm.runInNewContext(script, {
            inputId: "count-input-1",
            document: {
                getElementById: () => input,
                execCommand(command, showUi, text) { insertions.push([command, showUi, text]); return true; }
            }
        });
        for (const [text, expected] of [["٠١٢٣٤٥٦٧٨٩", "0123456789"], ["١0٢", "102"], ["-١", "-1"], ["١.٥", "1.5"]]) {
            let prevented = false;
            listeners[source]({ data: text, clipboardData: { getData: () => text }, preventDefault() { prevented = true; } });
            assert.equal(prevented, true);
            assert.deepEqual(insertions.at(-1), ["insertText", false, expected]);
        }
        const before = insertions.length;
        listeners[source]({ data: "12", clipboardData: { getData: () => "12" }, preventDefault() { assert.fail("ASCII uses browser input"); } });
        assert.equal(insertions.length, before);
    }
});

test("Arabic digits still reach the input when insertText is unavailable", () => {
    const listeners = {};
    const events = [];
    const input = {
        value: "7",
        focus() {},
        select() {},
        addEventListener(kind, listener) { listeners[kind] = listener; },
        dispatchEvent(event) { events.push(event.type); return true; }
    };
    vm.runInNewContext(script, {
        inputId: "count-input-1",
        Event: class { constructor(type, options) { this.type = type; this.bubbles = options?.bubbles; } },
        document: { getElementById: () => input, execCommand: () => false }
    });
    const typed = text => listeners.beforeinput({ data: text, preventDefault() {} });
    // The current value starts selected, so the first digit replaces it.
    typed("١");
    assert.equal(input.value, "1");
    typed("٢");
    assert.equal(input.value, "12");
    assert.deepEqual(events, ["input", "input"]);
});

function createStepperHarness() {
    const inputListeners = {};
    const stepperListeners = {};
    const documentListeners = {};
    const submitted = [];
    const stepButton = { closest: selector => (selector === "button" ? stepButton : null) };
    const outsideNode = { closest: () => null };
    // Done and missed buttons on the same deed row, and a mark button on another row.
    const doneButton = { closest: selector => (selector === ".mark-button" ? doneButton : null) };
    const doneIcon = { closest: selector => (selector === ".mark-button" ? doneButton : null) };
    const otherRowButton = { closest: selector => (selector === ".mark-button" ? otherRowButton : null) };
    const controls = { contains: node => node === doneButton || node === stepper };
    const stepper = {
        isConnected: true,
        closest: selector => (selector === ".deed-controls" ? controls : null),
        contains: node => node === input || node === stepButton || node === stepper,
        addEventListener(kind, listener) { stepperListeners[kind] = listener; },
        dispatchEvent(event) { submitted.push(event.type); return true; }
    };
    const input = {
        value: "10",
        focus() {},
        select() {},
        closest: selector => (selector === ".count-stepper" ? stepper : null),
        addEventListener(kind, listener) { inputListeners[kind] = listener; },
        dispatchEvent() { return true; }
    };
    const document = {
        getElementById: () => input,
        execCommand: () => true,
        addEventListener(kind, listener) { documentListeners[kind] = listener; },
        removeEventListener(kind, listener) {
            if (documentListeners[kind] === listener) {
                delete documentListeners[kind];
            }
        }
    };
    let nextTimerId = 1;
    const timers = new Map();
    vm.runInNewContext(script, {
        inputId: "count-input-1",
        Event: class { constructor(type, options) { this.type = type; this.bubbles = options?.bubbles; this.cancelable = options?.cancelable; } },
        setTimeout(fn, delay = 0) {
            const id = nextTimerId++;
            timers.set(id, { fn, delay });
            return id;
        },
        clearTimeout(id) {
            timers.delete(id);
        },
        document
    });
    const flushTimers = (maxDelay = Infinity) => {
        for (;;) {
            const next = [...timers.entries()].find(([, entry]) => entry.delay <= maxDelay);
            if (!next) {
                break;
            }
            const [id, entry] = next;
            timers.delete(id);
            entry.fn();
        }
    };
    return { input, stepper, stepButton, outsideNode, doneButton, doneIcon, otherRowButton, stepperListeners, documentListeners, submitted, timers, flushTimers };
}

test("tapping a stepper button keeps the inline stepper open", () => {
    const { stepButton, stepperListeners, submitted, flushTimers } = createStepperHarness();
    let mousedownPrevented = false;
    stepperListeners.pointerdown({ type: "pointerdown", target: stepButton });
    stepperListeners.mousedown({ type: "mousedown", target: stepButton, preventDefault() { mousedownPrevented = true; } });
    assert.equal(mousedownPrevented, true);
    // Focus leaving the input for null or an inside button during a stepper tap must not close it.
    stepperListeners.focusout({ relatedTarget: null });
    stepperListeners.focusout({ relatedTarget: stepButton });
    stepperListeners.pointerup({});
    stepperListeners.click({});
    flushTimers();
    assert.deepEqual(submitted, []);
});

test("moving focus outside by keyboard submits once and cleans up document listeners", () => {
    const { outsideNode, stepperListeners, documentListeners, submitted } = createStepperHarness();
    stepperListeners.focusout({ relatedTarget: outsideNode });
    assert.deepEqual(submitted, ["submit"]);
    assert.equal(documentListeners.pointerdown, undefined);
    assert.equal(documentListeners.pointerup, undefined);
    assert.equal(documentListeners.pointercancel, undefined);
    assert.equal(documentListeners.click, undefined);
});

test("clicking an outside control saves synchronously in capture click before unmount and submits once", () => {
    const { stepper, outsideNode, stepperListeners, documentListeners, submitted, flushTimers } = createStepperHarness();
    // Pressing outside must not collapse layout before pointerup resolves the click target.
    documentListeners.pointerdown({ target: outsideNode });
    assert.deepEqual(submitted, []);
    stepperListeners.focusout({ relatedTarget: outsideNode });
    assert.deepEqual(submitted, []);
    documentListeners.pointerup({ target: outsideNode });
    assert.deepEqual(submitted, []);
    // Capture click submits synchronously before the target click handler changes the day and unmounts the stepper.
    documentListeners.click({ target: outsideNode });
    assert.deepEqual(submitted, ["submit"]);
    stepper.isConnected = false;
    flushTimers();
    assert.deepEqual(submitted, ["submit"]);
    assert.equal(documentListeners.pointerdown, undefined);
    assert.equal(documentListeners.pointerup, undefined);
    assert.equal(documentListeners.pointercancel, undefined);
    assert.equal(documentListeners.click, undefined);
});

test("pointer outside without a click falls back to deferred submit once", () => {
    const { outsideNode, stepperListeners, documentListeners, submitted, flushTimers } = createStepperHarness();
    documentListeners.pointerdown({ target: outsideNode });
    stepperListeners.focusout({ relatedTarget: outsideNode });
    documentListeners.pointercancel({ target: outsideNode });
    assert.deepEqual(submitted, []);
    flushTimers();
    assert.deepEqual(submitted, ["submit"]);
    assert.equal(documentListeners.pointerdown, undefined);
    assert.equal(documentListeners.pointerup, undefined);
    assert.equal(documentListeners.pointercancel, undefined);
    assert.equal(documentListeners.click, undefined);
});

test("cancelling with Escape or submitting the form cleans up outside listeners", () => {
    const first = createStepperHarness();
    assert.equal(typeof first.documentListeners.pointerdown, "function");
    first.stepperListeners.keydown({ key: "Escape" });
    assert.deepEqual(first.submitted, []);
    assert.equal(first.documentListeners.pointerdown, undefined);
    assert.equal(first.documentListeners.pointerup, undefined);
    assert.equal(first.documentListeners.pointercancel, undefined);
    assert.equal(first.documentListeners.click, undefined);

    const second = createStepperHarness();
    assert.equal(typeof second.documentListeners.pointerdown, "function");
    second.stepperListeners.submit({});
    assert.equal(second.documentListeners.pointerdown, undefined);
    assert.equal(second.documentListeners.pointerup, undefined);
    assert.equal(second.documentListeners.pointercancel, undefined);
    assert.equal(second.documentListeners.click, undefined);
});

test("disconnected steppers remove their outside pointer listeners", () => {
    const { stepper, outsideNode, documentListeners, submitted } = createStepperHarness();
    assert.equal(typeof documentListeners.pointerdown, "function");
    assert.equal(typeof documentListeners.pointerup, "function");
    assert.equal(typeof documentListeners.pointercancel, "function");
    assert.equal(typeof documentListeners.click, "function");
    stepper.isConnected = false;
    documentListeners.pointerdown({ target: outsideNode });
    assert.equal(documentListeners.pointerdown, undefined);
    assert.equal(documentListeners.pointerup, undefined);
    assert.equal(documentListeners.pointercancel, undefined);
    assert.equal(documentListeners.click, undefined);
    assert.deepEqual(submitted, []);
});

test("pressing inside and releasing outside clears pointerInside so later focusout submits", () => {
    const { input, outsideNode, stepperListeners, documentListeners, submitted } = createStepperHarness();
    stepperListeners.pointerdown({ type: "pointerdown", target: input });
    // Releasing outside fires the document capture listener without firing pointerup on the stepper.
    documentListeners.pointerup({ target: outsideNode });
    assert.deepEqual(submitted, []);
    stepperListeners.focusout({ relatedTarget: outsideNode });
    assert.deepEqual(submitted, ["submit"]);
});

test("iOS touch order on a stepper button keeps the stepper open across 0ms tick before focusout and click", () => {
    const { stepButton, outsideNode, stepperListeners, documentListeners, submitted, timers, flushTimers } = createStepperHarness();
    // On iOS Safari, pointerdown and pointerup finish before compatibility focusout(null) and click arrive.
    documentListeners.pointerdown({ target: stepButton });
    stepperListeners.pointerdown({ type: "pointerdown", target: stepButton });
    documentListeners.pointerup({ target: stepButton });
    stepperListeners.pointerup({ target: stepButton });
    // A 0ms timer tick must not clear pointerInside before focusout runs.
    flushTimers(0);
    stepperListeners.focusout({ relatedTarget: null });
    assert.deepEqual(submitted, []);
    stepperListeners.click({ target: stepButton });
    assert.deepEqual(submitted, []);
    assert.equal(timers.size, 0);
    // After click clears pointerInside, a later focusout outside still submits.
    stepperListeners.focusout({ relatedTarget: outsideNode });
    assert.deepEqual(submitted, ["submit"]);
});

test("cancelled inside touch falls back to clearing pointerInside after the 400ms timer", () => {
    const { stepButton, outsideNode, stepperListeners, documentListeners, submitted, flushTimers } = createStepperHarness();
    documentListeners.pointerdown({ target: stepButton });
    stepperListeners.pointerdown({ type: "pointerdown", target: stepButton });
    documentListeners.pointercancel({ target: stepButton });
    stepperListeners.pointercancel({ target: stepButton });
    flushTimers(0);
    stepperListeners.focusout({ relatedTarget: null });
    assert.deepEqual(submitted, []);
    flushTimers(400);
    stepperListeners.focusout({ relatedTarget: outsideNode });
    assert.deepEqual(submitted, ["submit"]);
});

test("tapping done or missed on the same row does not save the typed count first (#353)", () => {
    // Touch and mouse order: pointerdown, focusout, pointerup, capture click, then the button's click.
    for (const target of ["doneButton", "doneIcon"]) {
        const harness = createStepperHarness();
        const { stepperListeners, documentListeners, submitted, flushTimers } = harness;
        documentListeners.pointerdown({ target: harness[target] });
        stepperListeners.focusout({ relatedTarget: null });
        documentListeners.pointerup({ target: harness[target] });
        flushTimers();
        documentListeners.click({ target: harness[target] });
        flushTimers();
        assert.deepEqual(submitted, [], target);
        assert.equal(documentListeners.pointerdown, undefined, target);
        assert.equal(documentListeners.click, undefined, target);
    }
});

test("moving focus by keyboard to a mark button on the same row keeps the draft unsaved (#353)", () => {
    const { doneButton, stepperListeners, documentListeners, submitted } = createStepperHarness();
    stepperListeners.focusout({ relatedTarget: doneButton });
    assert.deepEqual(submitted, []);
    // Pressing Enter on the button fires click without a pointer.
    documentListeners.click({ target: doneButton });
    assert.deepEqual(submitted, []);
    assert.equal(documentListeners.click, undefined);
});

test("a mark button on another row still saves the typed count first", () => {
    const { otherRowButton, stepperListeners, documentListeners, submitted } = createStepperHarness();
    documentListeners.pointerdown({ target: otherRowButton });
    stepperListeners.focusout({ relatedTarget: null });
    documentListeners.pointerup({ target: otherRowButton });
    documentListeners.click({ target: otherRowButton });
    assert.deepEqual(submitted, ["submit"]);
});

test("a cancelled tap on a row mark button does not block a later outside save", () => {
    const { doneButton, outsideNode, stepperListeners, documentListeners, submitted, flushTimers } = createStepperHarness();
    documentListeners.pointerdown({ target: doneButton });
    stepperListeners.focusout({ relatedTarget: null });
    documentListeners.pointercancel({ target: doneButton });
    flushTimers();
    assert.deepEqual(submitted, []);
    documentListeners.pointerdown({ target: outsideNode });
    documentListeners.pointerup({ target: outsideNode });
    documentListeners.click({ target: outsideNode });
    assert.deepEqual(submitted, ["submit"]);
});
