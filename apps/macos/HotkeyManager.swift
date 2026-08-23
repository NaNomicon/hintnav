// Global hotkey manager wrapping Carbon's RegisterEventHotKey.
//
// Why Carbon, not NSEvent: a global monitor (`addGlobalMonitorForEvents`)
// observes only — the keypress still reaches the app below. Carbon *takes*
// the key (consumes it), so ⌥⌘K never leaks into the target app's normal key
// handling, and it needs no extra TCC grant beyond the AX permission already
// declared (Carbon hotkeys are registration-based, not access-gated).
//
// Design mirrors wxtsky/CodeIsland's GlobalHotKeyManager and umputun/agterm's
// GlobalHotkey.swift: a `@convention(c)` C trampoline recovers this manager
// from the Carbon userData pointer. GetApplicationEventTarget delivers on the
// main run loop, so the callback already runs on main (where the overlay lives
// and the AX walk must run — ffi.rs contract). The DispatchQueue.main.async hop
// is a re-entrancy guard, not a thread hop: it defers onToggle to the next run
// loop iteration so a toggle that re-enters the Carbon dispatch can't recurse.
//
// One Carbon quirk worth knowing: the hotkey fires only while hintnav is NOT
// the frontmost app. That's fine here — the overlay is a `.nonactivatingPanel`
// that is click-through and never becomes key, so the target app always stays
// frontmost. A local-monitor fallback (needed by launcher-apps that can take
// focus) is unnecessary; revisit only if the shell ever becomes active.

import Carbon.HIToolbox
import AppKit

final class HotkeyManager {
    /// Toggle key: Option+Command+K (kVK_ANSI_K, physical position so it
    /// works across keyboard layouts). Option+Cmd avoids Cmd+Tab / Spotlight
    /// (⌥⌘Space) collisions. Hardcoded — no config surface yet; add one when
    /// the hotkey needs to be user-recordable.
    private static let keyCode: UInt32 = UInt32(kVK_ANSI_K)
    private static let modifiers: UInt32 = UInt32(optionKey | cmdKey)

    /// Retained so Carbon doesn't drop the registration; nil = not registered.
    private var hotKeyRef: EventHotKeyRef?
    /// Retained so a re-register doesn't leak a handler (RemoveEventHandler on
    /// teardown); nil until register() succeeds.
    private var eventHandler: EventHandlerRef?
    /// Carbon fires on the main run loop; callback hops here via
    /// DispatchQueue.main.async (see class doc).
    var onToggle: (() -> Void)?

    deinit {
        unregister()
    }

    /// Registers the global hotkey. Returns true if registered, false if the
    /// combo is already taken (eventHotKeyExistsErr = -9878) — the app should
    /// keep running with the overlay auto-refresh but no key toggle, and log
    /// the reason rather than crash.
    @discardableResult
    func register() -> Bool {
        // signature: 4-char OSType, id disambiguates multiple hotkeys sharing
        // a signature. 'HNKV' (0x484E4B56) + id 1.
        let hotKeyID = EventHotKeyID(signature: OSType(0x484E4B56), id: 1)

        var eventType = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )
        // UserData passed through the C trampoline to recover `self`.
        let context = Unmanaged.passUnretained(self).toOpaque()
        var handler: EventHandlerRef?
        guard InstallEventHandler(
            GetApplicationEventTarget(),
            hotKeyEventHandler,
            1,
            &eventType,
            context,
            &handler
        ) == noErr else {
            return false
        }
        eventHandler = handler

        var outRef: EventHotKeyRef?
        let status = RegisterEventHotKey(
            Self.keyCode,
            Self.modifiers,
            hotKeyID,
            GetApplicationEventTarget(),
            0,
            &outRef
        )
        guard status == noErr, let ref = outRef else {
            // -9878 = eventHotKeyExistsErr: another app owns ⌥⌘K. Log, don't
            // crash; toggle just won't work.
            if status == OSStatus(eventHotKeyExistsErr) {
                NSLog("hintnav: global hotkey ⌥⌘K already in use (eventHotKeyExistsErr) — toggle disabled")
            } else {
                NSLog("hintnav: RegisterEventHotKey failed with status %d", status)
            }
            // Don't leave the handler installed with no hotkey behind it.
            if let handler = eventHandler {
                RemoveEventHandler(handler)
                eventHandler = nil
            }
            return false
        }

        hotKeyRef = ref
        return true
    }

    func unregister() {
        if let ref = hotKeyRef {
            UnregisterEventHotKey(ref)
            hotKeyRef = nil
        }
        if let handler = eventHandler {
            RemoveEventHandler(handler)
            eventHandler = nil
        }
    }

    /// C trampoline — must be `@convention(c)` to match Carbon's
    /// EventHandlerUPP. Recovers the manager from the userData we passed at
    /// registration, pulls the fired hotkey id, and hops to main.
    private let hotKeyEventHandler: EventHandlerUPP = { _, event, userData -> OSStatus in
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
        let manager = Unmanaged<HotkeyManager>.fromOpaque(userData).takeUnretainedValue()
        DispatchQueue.main.async {
            manager.onToggle?()
        }
        // noErr consumes the key — it does NOT reach the app below.
        return noErr
    }
}
