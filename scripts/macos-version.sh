# Sourced by the bundle builder and verifier from the repository root.
version=$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)
if [[ ! $version =~ ^([0-9]+\.[0-9]+\.[0-9]+)(-rc\.([1-9][0-9]*))?$ ]]; then
    echo "Unsupported macOS version $version" >&2
    exit 1
fi
short_version=${BASH_REMATCH[1]}
candidate=${BASH_REMATCH[3]:-}
build_version=$short_version
if [[ -n $candidate ]]; then
    if (( candidate > 255 )); then
        echo "macOS candidate number must be between 1 and 255" >&2
        exit 1
    fi
    build_version+="fc$candidate"
fi
