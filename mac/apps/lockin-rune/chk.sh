#!/bin/bash
# Build or test, showing only this app's own errors (the framework's warnings are hidden).
cd "$(dirname "$0")"; cargo "${@:-build}" --message-format short 2>&1 | grep -E "^(src|examples)/.*error|^error|^test .*FAILED|panicked|^test result|left:|right:|linking" | cut -c1-330 | head -${N:-45}
