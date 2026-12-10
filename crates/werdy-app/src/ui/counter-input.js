const input = document.getElementById(inputId);
if (input) {
    // The current value starts selected, so the first typed digit replaces it.
    let replace = true;
    // Number inputs can discard Arabic digits before Rust receives an input event.
    const insertArabicDigits = (event, text) => {
        if (!/[٠-٩]/u.test(text)) {
            replace = false;
            return;
        }
        event.preventDefault();
        const ascii = text.replace(/[٠-٩]/gu, digit => String(digit.charCodeAt(0) - 0x0660));
        // Number inputs do not support setRangeText. This keeps selection and emits input.
        if (!document.execCommand("insertText", false, ascii)) {
            // Some WebViews disable insertText. Number inputs hide the caret
            // position, so replace the selected value once, then append.
            input.value = replace ? ascii : input.value + ascii;
            input.dispatchEvent(new Event("input", { bubbles: true }));
        }
        replace = false;
    };
    input.addEventListener("beforeinput", event => insertArabicDigits(event, event.data || ""));
    input.addEventListener("paste", event => insertArabicDigits(event, event.clipboardData?.getData("text") || ""));

    const stepper = typeof input.closest === "function" ? input.closest(".count-stepper") : null;
    if (stepper) {
        let pointerInside = false;
        let pointerInsideTimer = null;
        let outsidePending = false;
        let closingOutside = false;
        let outsideAttached = false;
        const POINTER_INSIDE_FALLBACK_MS = 400;
        const defer = fn => {
            if (typeof setTimeout === "function") {
                setTimeout(fn, 0);
            } else {
                fn();
            }
        };
        const clearPointerInsideTimer = () => {
            if (pointerInsideTimer !== null) {
                if (typeof clearTimeout === "function") {
                    clearTimeout(pointerInsideTimer);
                }
                pointerInsideTimer = null;
            }
        };
        const resetPointerInside = () => {
            clearPointerInsideTimer();
            pointerInside = false;
        };
        const schedulePointerInsideClear = () => {
            clearPointerInsideTimer();
            if (typeof setTimeout === "function") {
                pointerInsideTimer = setTimeout(() => {
                    pointerInsideTimer = null;
                    pointerInside = false;
                    // Submit if keyboard focus moved outside the stepper while pointerInside was active.
                    if (stepper.isConnected !== false && document.activeElement && !isInside(document.activeElement)) {
                        submitStepper();
                    }
                }, POINTER_INSIDE_FALLBACK_MS);
            } else {
                pointerInside = false;
            }
        };
        const isInside = node => Boolean(node && typeof stepper.contains === "function" && stepper.contains(node));
        // A done or missed button on the same deed row replaces the typed count,
        // so tapping one must not save the draft first and then toggle it off (#353).
        const controls = typeof stepper.closest === "function" ? stepper.closest(".deed-controls") : null;
        const isRowMarkButton = node => {
            if (!controls || !node || isInside(node) || typeof node.closest !== "function") {
                return false;
            }
            const button = node.closest(".mark-button");
            return Boolean(button && typeof controls.contains === "function" && controls.contains(button));
        };
        let markTapPending = false;
        const cleanupOutside = () => {
            clearPointerInsideTimer();
            if (!outsideAttached) {
                return;
            }
            outsideAttached = false;
            if (typeof document.removeEventListener === "function") {
                document.removeEventListener("pointerdown", onOutsidePointerDown, true);
                document.removeEventListener("pointerup", onOutsidePointerFinish, true);
                document.removeEventListener("pointercancel", onOutsidePointerFinish, true);
                document.removeEventListener("click", onOutsideClick, true);
            }
        };
        const attachOutside = () => {
            if (outsideAttached || typeof document.addEventListener !== "function") {
                return;
            }
            outsideAttached = true;
            document.addEventListener("pointerdown", onOutsidePointerDown, true);
            document.addEventListener("pointerup", onOutsidePointerFinish, true);
            document.addEventListener("pointercancel", onOutsidePointerFinish, true);
            document.addEventListener("click", onOutsideClick, true);
        };
        const submitStepper = () => {
            markTapPending = false;
            resetPointerInside();
            outsidePending = false;
            closingOutside = false;
            cleanupOutside();
            stepper.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
        };
        const onStepperPointerDown = event => {
            clearPointerInsideTimer();
            pointerInside = true;
            outsidePending = false;
            closingOutside = false;
            replace = false;
            // Keep focus on the input when clicking a stepper button so blur does not close the stepper.
            if (event.type === "mousedown" && typeof event.target?.closest === "function" && event.target.closest("button")) {
                event.preventDefault();
            }
        };
        const onOutsidePointerDown = event => {
            if (stepper.isConnected === false) {
                resetPointerInside();
                cleanupOutside();
                return;
            }
            markTapPending = false;
            if (isInside(event.target)) {
                return;
            }
            if (isRowMarkButton(event.target)) {
                // Let the mark button's own click decide the mark, without saving the draft.
                resetPointerInside();
                outsidePending = false;
                closingOutside = false;
                markTapPending = true;
                return;
            }
            // Wait until pointerup and capture click so layout stays still before the tap target is resolved.
            resetPointerInside();
            outsidePending = true;
        };
        const onOutsideClick = event => {
            if (stepper.isConnected === false) {
                resetPointerInside();
                outsidePending = false;
                closingOutside = false;
                cleanupOutside();
                return;
            }
            if (markTapPending || isRowMarkButton(event.target)) {
                // The mark changes and the field closes on its own once the button runs.
                markTapPending = false;
                outsidePending = false;
                closingOutside = false;
                cleanupOutside();
                return;
            }
            if ((!outsidePending && !closingOutside) || isInside(event.target)) {
                return;
            }
            // Save synchronously in capture click before a day switch or tab button unmounts the stepper.
            submitStepper();
        };
        const onOutsidePointerFinish = event => {
            if (stepper.isConnected === false) {
                resetPointerInside();
                outsidePending = false;
                closingOutside = false;
                cleanupOutside();
                return;
            }
            if (!outsidePending && isInside(event?.target)) {
                return;
            }
            resetPointerInside();
            if (!outsidePending) {
                return;
            }
            outsidePending = false;
            closingOutside = true;
            // Fallback when a pointer gesture ends without a click, such as a drag or cancel.
            defer(() => {
                if (!closingOutside) {
                    return;
                }
                closingOutside = false;
                if (stepper.isConnected === false) {
                    cleanupOutside();
                    return;
                }
                submitStepper();
            });
        };

        stepper.addEventListener("pointerdown", onStepperPointerDown);
        stepper.addEventListener("mousedown", onStepperPointerDown);
        stepper.addEventListener("click", resetPointerInside);
        stepper.addEventListener("pointerup", schedulePointerInsideClear);
        stepper.addEventListener("pointercancel", schedulePointerInsideClear);
        stepper.addEventListener("submit", () => {
            resetPointerInside();
            outsidePending = false;
            cleanupOutside();
        });
        stepper.addEventListener("keydown", event => {
            if (event.key === "Escape") {
                resetPointerInside();
                outsidePending = false;
                cleanupOutside();
            }
        });
        stepper.addEventListener("focusin", () => {
            if (stepper.isConnected !== false) {
                attachOutside();
            }
        });
        stepper.addEventListener("focusout", event => {
            if (stepper.isConnected === false) {
                cleanupOutside();
                return;
            }
            if (pointerInside || outsidePending || closingOutside || markTapPending || isInside(event.relatedTarget) || isRowMarkButton(event.relatedTarget)) {
                return;
            }
            submitStepper();
        });
        attachOutside();
    }

    input.focus();
    input.select();
}
