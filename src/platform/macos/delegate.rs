//! Answers macOS when the user opens boomrust again, clicks its Dock icon or quits it there.

use objc2::{
    MainThreadMarker, MainThreadOnly, class, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{NSApplication, NSApplicationDelegate, NSApplicationTerminateReply};

/// What to do when the user opens boomrust again, and whether it may quit now.
#[derive(Clone, Copy)]
pub struct Answers {
    pub opened_again: fn(),
    pub may_quit: fn() -> bool,
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this one does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Answers]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn opened_again(&self, _: &NSApplication, _: Bool) -> Bool {
            (objc2::DefinedClass::ivars(self).opened_again)();
            Bool::NO
        }

        #[unsafe(method(applicationShouldTerminate:))]
        fn may_quit(&self, _: &NSApplication) -> NSApplicationTerminateReply {
            if (objc2::DefinedClass::ivars(self).may_quit)() {
                NSApplicationTerminateReply::TerminateNow
            } else {
                NSApplicationTerminateReply::TerminateCancel
            }
        }
    }
);

pub fn install(mtm: MainThreadMarker, answers: Answers) {
    let this = Delegate::alloc(mtm).set_ivars(answers);
    // SAFETY: NSObject's `init` has this signature.
    let delegate: Retained<Delegate> = unsafe { msg_send![super(this), init] };
    NSApplication::sharedApplication(mtm).setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // The app does not keep it alive, and it is needed until boomrust quits.
    std::mem::forget(delegate);
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this one does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = fn()]
    struct Reopener;

    impl Reopener {
        #[unsafe(method(openedAgain:reply:))]
        fn opened_again(&self, _: &AnyObject, _: &AnyObject) {
            (objc2::DefinedClass::ivars(self))();
        }
    }
);

/// For a process that has a delegate already. Call this once it runs, because macOS sets a
/// handler of its own at the start.
pub fn when_opened_again(mtm: MainThreadMarker, then: fn()) {
    // From AppleEvents.h: kCoreEventClass and kAEReopenApplication.
    const CLASS: u32 = u32::from_be_bytes(*b"aevt");
    const REOPEN: u32 = u32::from_be_bytes(*b"rapp");
    let this = Reopener::alloc(mtm).set_ivars(then);
    // SAFETY: NSObject's `init` has this signature, and so has the manager's method. The
    // handler takes the event and the reply, and is never freed.
    unsafe {
        let handler: Retained<Reopener> = msg_send![super(this), init];
        let manager: Retained<AnyObject> =
            msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let _: () = msg_send![
            &*manager,
            setEventHandler: &*handler,
            andSelector: sel!(openedAgain:reply:),
            forEventClass: CLASS,
            andEventID: REOPEN,
        ];
        std::mem::forget(handler);
    }
}
