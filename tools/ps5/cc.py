#!/usr/bin/env python3
"""The C compiler of the PlayStation 5 target, for crates that build C (docs/ps5.md).

The cc crate names the target after Rust's, which would undo the target the SDK's compiler sets.
"""

import os
import sys

compiler = os.path.join(os.environ["PS5_PAYLOAD_SDK"], "bin/prospero-clang")
os.execv(compiler, [compiler, *(a for a in sys.argv[1:] if not a.startswith("--target="))])
