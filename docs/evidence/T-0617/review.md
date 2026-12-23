# Tests that failed on GitHub's machines

Card: TASK-145 (`my021onk-mj-fbnrb2`). Both tests failed in runs 50599094972 and 51319688465.

- `read_aloud_speaks_the_plan_through_system_speech` plays real speech. It is now skipped only
  when speech reports "Audio device error" **and** Windows counts no sound output device
  (`waveOutGetNumDevs`). Any other failure still fails the test.
- `a_file_name_rejects_paths_and_separators` checked a `C:\...` path on every system. Only
  Windows splits a path at a backslash, so that one check now runs only on Windows.

The three simulated cases came from temporary edits to the test (a fixed error text and a fixed
device count), which were removed afterwards. [focused.log](focused.log) shows the four speech cases (one real, three with a simulated error)
and both tests on this computer, which has four sound devices. The product code is unchanged.

Limit: only a run on GitHub can show the result on a machine without sound and on Linux. The
card stays open until that run is read.
