# Accessibility checks for Satz

Check rendered pages for missing image descriptions, unlabeled controls
and other problems before publishing a site. Definite failures stop
the build. The checker works offline and reads the HTML supplied by Satz.
It does not run scripts or evaluate stylesheets.

## Installation

Start with a Satz site that has a layout and a visual theme.
[Verify a release](#verify-a-release) or [build a local module](#local-module).
Both methods set `MODULE`. From your site root, run

```sh
satz plugins install --local "$MODULE"
```

Append this table to `satz.toml`, using the version printed by the installer.

```toml
[[plugins]]
tag = "installed_source"
[plugins.value.key]
tag = "local"
value = { name = "satz-plugin-accessibility", version = "0.1.0" }
```

Run `satz build` and inspect the diagnostics. For example, an image missing
its `alt` attribute triggers `img-alt`. Add a description, or use `alt=""`
when the image is purely decorative.

## Rule catalogue 1.0.0

`catalogue.json` defines the rules. The guest embeds the catalogue and owns
the findings, manual checklist and diagnostics. The build coordinator
validates the input pages and assets, checks the response identity and
attaches the module identifier to each diagnostic.

| Rule | Kind | Criteria | Checks |
|---|---|---|---|
| html-lang | definite | 3.1.1 | root `html` has a well-formed `lang` |
| page-title | definite | 2.4.2 | a `title` with nonblank text exists |
| img-alt | definite | 1.1.1 | `img`, `input type=image`, `area href`, `role=img` carry a text alternative; `alt=""` on `img` is decorative |
| img-alt-meaning | manual | 1.1.1 | a nonempty alternative needs human review of its meaning |
| control-label | definite | 1.3.1, 4.1.2 | form controls are named by a label, `aria-label` or `aria-labelledby` |
| control-label-weak-name | heuristic | 1.3.1, 4.1.2 | a control named only by `title` or `placeholder` |
| link-button-name | definite | 4.1.2, 2.4.4 | links and buttons have an accessible name (links report 2.4.4) |
| name-weak-title | heuristic | 4.1.2 | a link or button named only by `title` |
| name-ref-duplicate-id | heuristic | 1.3.1 | a `label for` or `aria-labelledby` reference to a duplicated id |
| manual-review | manual | site checklist | criteria that need manual or browser review |

Severity is derived, never chosen: a definite failure is an `error`, a
heuristic failure a `warning`, and every pass, manual and not-evaluated finding
is `information`. Duplicate ids and other parse diagnostics never become WCAG
failures, and criterion 4.1.1 is never reported.

Passes are reported once per page and definite element rule; failures once per
element, with an `html > body:nth-of-type(1) > ...` selector and the element's
start tag as evidence (attribute values escaped, control characters written as
character references). Evidence never includes text content.

Elements inside `template`, or in a subtree with `hidden`, `aria-hidden="true"`
or `inert`, are not checked. A page whose source has no `<html` start tag
reports `not_evaluated` for its definite rules.

## Limits

Every report carries these limits:

- CSS-dependent visibility is not evaluated: only the hidden attribute,
  `aria-hidden="true"`, `inert` and template content hide elements.
- Rules read static HTML elements, attributes and text; scripts are never run
  and accessible names are approximated.
- A check with zero failures is not WCAG 2.2 conformance or certification.
- Browser, keyboard, assistive-technology and manual checks remain required.

The site checklist lists 1.1.1, 1.4.3, 1.4.10, 1.4.11, 2.1.1, 2.4.2, 2.4.7,
2.4.11, 2.5.8 and 4.1.2 with the reason each needs manual or browser review.

## Local module

From this checkout, run

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --release --target wasm32-unknown-unknown
dir="${CARGO_TARGET_DIR:-$PWD/target}/wasm32-unknown-unknown/release"
export MODULE="$(cd "$dir" && pwd)/satz-plugin-accessibility.wasm"
cp "$dir/satz_plugin_accessibility.wasm" "$MODULE"
```

Cargo may hard-link the output. The copy gives Satz a standalone file to install.

## Verify a release

The signature and build attestation cover `satz-plugin-accessibility.wasm`.
Unpack the download before verification. Only install the module after
both checks pass. The same signature works on the installed bytes.

For the compressed signature on [v0.2.0](https://github.com/satz-rs/satz-plugin-accessibility/blob/v0.2.0/README.md#verify-a-release), follow that release’s instructions.

Use GitHub CLI and Cosign in an empty directory. Set `TAG` to the release tag
and `COMMIT` to the full commit ID you reviewed. Stop if either check fails.

```sh
set -eu
: "${TAG:?Set the reviewed release tag}" "${COMMIT:?Set the reviewed commit ID}"
repo=satz-rs/satz-plugin-accessibility
workflow="$repo/.github/workflows/artifacts.yml"
file=satz-plugin-accessibility.wasm
assets=$(gh release view "$TAG" --repo "$repo" --json assets --jq '.assets[].name')
download="$file"
if printf '%s\n' "$assets" | grep -Fxq "$file.gz"; then download="$file.gz"; fi
gh release download "$TAG" --repo "$repo" -p "$download" -p "$file.sigstore.json"
if [ "$download" != "$file" ]; then gzip -dk "$download"; fi
cosign verify-blob --bundle "$file.sigstore.json" \
  --certificate-identity "https://github.com/$workflow@refs/tags/$TAG" \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com "$file"
gh attestation verify "$file" --repo "$repo" \
  --signer-workflow "$workflow" --source-ref "refs/tags/$TAG" \
  --source-digest "$COMMIT" --deny-self-hosted-runners
sha256sum "$download"
export MODULE="$PWD/$file"
```

## Project

[Contributing](CONTRIBUTING.md) · [Accessibility](ACCESSIBILITY.md) ·
[Security](SECURITY.md) · [Code of conduct](CODE_OF_CONDUCT.md)

Licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).

See the [third-party notices](NOTICES.md) and [rule catalogue](catalogue.json).
