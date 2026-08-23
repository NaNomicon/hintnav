// Captures hint letters + Esc while the overlay is shown, via Carbon
// RegisterEventHotKey.
//
// Why Carbon, not NSEvent: the shell is `.accessory` with a `.nonactivatingPanel`
// overlay — hintnav is NEVER key, so `addLocalMonitorForEvents(.keyDown)`
// would never fire (local monitors only see events while the app is key), and
// a global monitor only *observes* (the key still reaches the app below).
// Carbon *consumes* the key (returns noErr), so typing a hint letter while
// hints are shown activates the element instead of leaking into the target
// app. Same mechanism as the ⌥⌘K toggle (HotkeyManager), minus modifiers — the
// hint letters are plain single keys.
//
// This does not disturb the target app's typing: the keys are registered only
// while hints are shown (register()/unregister() bracket the overlay), and
// unregistering releases them back to the system.
//
// Design mirrors HotkeyManager: a `@convention(c)` trampoline recovers this
// manager from the Carbon userData pointer; GetApplicationEventTarget delivers
// on the main run loop, and the DispatchQueue.main.async hop defers the callback
// out of the Carbon dispatch (re-entrancy guard, same rationale). One
// EventHotKeyID per key (id = letter index 0-25, Esc = 26), all under a single
// distinct signature so the shared kEventHotKeyPressed handler can tell hint
// keys from the ⌥⌘K toggle and ignore everything else.

import Carbon.HIToolbox
import AppKit

final class HintKeyManager {
    /// 'HNKH' — distinct from the ⌥⌘K toggle's 'HNKV' so the handler can
    /// ignore the toggle's hotkey events.
    private static let signature: OSType = OSType(0x48544B48)
    private static let hintLetters = "abcdefghijklmnopqrstuvwxyz"
    /// Esc hotkey id, one past the last letter id (25).
    private static let escID: UInt32 = 26

    /// Fired on the main thread for a hint key, or nil for Esc.
    var onHint: ((Character?) -> Void)?

    /// Retained so Carbon doesn't drop the registrations.
    private var hotKeyRefs: [EventHotKeyRef] = []
    /// Retained so a re-register doesn't leak a handler.
    private var eventHandler: EventHandlerRef?

    deinit { unregister() }

    /// Registers a-z + Esc as global hotkeys. Returns true if at least one
    /// registered (a key already claimed by another app is skipped, not fatal —
    /// the rest still work).
    @discardableResult
    func register() -> Bool {
        guard eventHandler == nil else { return true } // already registered

        var eventType = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )
        let context = Unmanaged.passUnretained(self).toOpaque()
        var handler: EventHandlerRef?
        guard InstallEventHandler(
            GetApplicationEventTarget(),
            hintKeyEventHandler,
            1,
            &eventType,
            context,
            &handler
        ) == noErr else {
            return false
        }
        eventHandler = handler

        // a-z (kVK_ANSI_A = 0 ... kVK_ANSI_Z = 25) + Esc, one hotkey per letter.
        for idx in 0...Int(Self.escID) {
            let keyCode: UInt32 = idx == Int(Self.escID)
                ? UInt32(kVK_Escape)
                : UInt32(UInt16(kVK_ANSI_A) + UInt16(idx))
            let id = EventHotKeyID(signature: Self.signature, id: UInt32(idx))
            var outRef: EventHotKeyRef?
            if RegisterEventHotKey(keyCode, 0, id, GetApplicationEventTarget(), 0, &outRef) == noErr,
               let ref = outRef {
                hotKeyRefs.append(ref)
            }
        }
        return !hotKeyRefs.isEmpty
    }

    func unregister() {
        if let handler = eventHandler {
            RemoveEventHandler(handler)
            eventHandler = nil
        }
        for ref in hotKeyRefs {
            UnregisterEventHotKey(ref)
        }
        hotKeyRefs.removeAll()
    }

    /// C trampoline — must be `@convention(c)` to match Carbon's EventHandlerUPP.
    /// Recovers the manager from userData, reads the fired hotkey id, and hops
    /// to main. Returns noErr (consumes) only for a hint key under our
    /// signature; anything else passes through unhandled.
    private let hintKeyEventHandler: EventHandlerUPP = { _, event, userData -> OSStatus in
        guard let event, let userData else {
            return OSStatus(eventNotHandledErr)
        }
        var firedID = EventHotKeyID()
        guard GetEventParameter(
            event,
            EventParamName(kEventParamDirectObject),
            EventParamType(typeEventHotKeyID),
            nil,
            MemoryLayout<EventHotKeyID>.size,
            nil,
            &firedID
        ) == noErr else {
            return OSStatus(eventNotHandledErr)
        }
        guard firedID.signature == HintKeyManager.signature else {
            return OSStatus(eventNotHandledErr)
        }
        let manager = Unmanaged<HintKeyManager>.fromOpaque(userData).takeUnretainedValue()
        let idx = Int(firedID.id)
        DispatchQueue.main.async {
            if idx == Int(HintKeyManager.escID) {
                manager.onHint?(nil)
            } else if idx >= 0, idx < HintKeyManager.hintLetters.count {
                let letters = HintKeyManager.hintLetters
                let char = letters[letters.index(letters.startIndex, offsetBy: idx)]
                manager.onHint?(char)
            }
        }
        // noErr consumes the key — it does NOT reach the app below.
        return noErr
    }
}
