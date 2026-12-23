# BUG-150 — delayed startup question

The queue used to store just the question. Once the connection became usable,
the sender took an excerpt from whichever tab was then active. The queue now
retains the originating tab ID (including no tab), checks it at send time and
is discarded on document changes or disconnect. No change to service privileges.

Before the fix, `cargo test --offline --locked -p pdfxi-app --features ui,pdfium --lib launch_question`
exited 101: the cancellation test failed at `switch` while the original-tab
control passed. The existing conversation reset test passed without the fix.
With the fix, the first Assistant run passed 49/49. Final results are in `check.log`.

The tests delay explicit pairing until after the tab action and use a local
stub, not a live model. They check switch, close, leave and return, disconnect,
new tab, and exactly one original prompt containing `amber compass lantern`.
This is a request-routing change; no visual layout or native controls changed.
