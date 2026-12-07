#!/usr/bin/env bash
# Builds a diffq wheel for Python 3.12 on this computer's processor, in a manylinux_2_28 container
# (Docker), into worker/wheels/. PyPI has none for Linux on ARM, where installing diffq would need
# a C compiler: the packages bring this one, and the engine installs it (`InstallPlan::with_local_wheels`).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
arch=$(uname -m)
[[ $arch == arm64 ]] && arch=aarch64
version=${DIFFQ_VERSION:-0.2.4}
out="$repo/worker/wheels"
mkdir -p "$out"
docker run --rm -v "$out":/out "quay.io/pypa/manylinux_2_28_$arch" bash -euc "
  /opt/python/cp312-cp312/bin/pip wheel --no-deps diffq==$version -w /tmp/wheel
  auditwheel repair /tmp/wheel/diffq-*.whl -w /out
  chmod a+r /out/*.whl
"
ls -l "$out"
