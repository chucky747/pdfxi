# Two corrections after the first full checks

1. The dead-control check found the Find bar's new button helper. `bar_button` and
   `option_box` are now in the check's list, so controls built with them are checked, and
   they have a stated exemption as helpers. All 55 control tests pass.
2. A test from T-0606 (BUG-145) failed once in the second full check:
   `frames_do_not_wait_for_a_slow_folder_or_repeat_its_scan` counted the scans before the
   slow folder's worker thread had started. Only the test was wrong. It now waits for that
   start. [test-race.log](test-race.log) shows the committed test failing when the worker
   starts 100 ms late, and the corrected test passing with and without the delay.
