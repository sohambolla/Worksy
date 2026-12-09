#!/bin/sh
# No colour outside the token layer (#57): every screen and widget draws from theme.rs.
# Run from worksy-rs/.
hits=$(grep -rnE 'Color::|color::hex|\bhex\(|oklcha?\(|\brgba?\(|from_oklab|\.mix\(|#[0-9a-fA-F]{6}\b' \
    crates/worksy/src --include='*.rs' | grep -v '^crates/worksy/src/theme\.rs:')
if [ -n "$hits" ]; then
    echo "Colours outside crates/worksy/src/theme.rs:"
    echo "$hits"
    exit 1
fi
echo "No colours outside theme.rs"
