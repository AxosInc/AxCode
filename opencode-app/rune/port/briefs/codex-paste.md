# codex-paste — the Codex auth.json login

Status: ported. The dialog, the method list and the paste view were already in the connect port; this run proves
the paste reaches the server's importer and lands a credentialed account.

## Reference

`packages/app/src/providers/connect/dialog.tsx` — the connect dialog: the integration list, the per-integration
method list, and the code step. For `codex-auth-json` the code step hides the browser button, swaps the
description, label and placeholder for the Codex pair, and submits the pasted text as the OAuth code.
`packages/core/src/plugin/provider/openai.ts` — the plugin behind it: `codexAuth` registers the
`codex-auth-json` method as an OAuth method of `type: "oauth"` with `mode: "code"`; `importCodexAuth` parses the
pasted file as `{ openai_api_key?, tokens? { access_token?, refresh_token?, id_token?, account_id?, expires_at? } }`,
refuses a file with no access and refresh token, reads `account_id` (or the access token's `chatgpt_account_id`),
decodes the id token's `email` for the label, and stores an OAuth credential. The label reads
`Codex <email>`.

Both files copied to `port/oracle/codex-paste/`.

## What Rune has

`features/connect/src/steps/auth.rs` — `code`: reads `conn::method(c).id`, and when it is `codex-auth-json` drops
the "open in browser" button and draws the Codex description, label and placeholder from
`provider.connect.codexAuth.*`; the field is a secret entry, so the value renders masked. Submission is the same
`ConnectRequest::Authorize { callback }` the reference uses for every code step, so the server's
`importCodexAuth` receives the text unchanged.

The method list, the add-account row and the active-account label live in `features/connect/src/dialog.rs` and
`features/connect/src/steps/accounts.rs`, the state machine in `features/connect/src/machine.rs`, and
`crates/opencode-kit/src/integration.rs` carries `credential_remove`, `credential_activate` and `credential_rename`.

## The run

Live against the server on `127.0.0.1:4097`:

- **The method appears.** OpenAI → add account lists `Codex auth.json (paste)` beside the two legacy Codex logins.
- **The view swaps.** Selecting it hides the browser button and shows the reference's description, the
  `auth.json contents` label, the mono placeholder and a masked field.
- **A bad file is refused by the server, in place.** A paste with the quotes stripped parsed to nothing: the
  field kept its text and the server's own message — "That file has no ChatGPT login. Run `codex login`, then
  paste the whole of ~/.codex/auth.json." — drew under the field.
- **A well-formed file lands an account.** A 311-byte auth.json with `tokens.access_token`, `refresh_token`,
  `account_id` and an `id_token` carrying `email` submitted, the dialog closed, the toast read "OpenAI connected —
  OpenAI models are now available to use.", and `GET /api/integration` reported
  `Codex paste-check@axosinc.dev` beside the account already there. The email came from the id token, so the
  label path matched the reference.
- **Removal is clean.** `DELETE /api/credential/<id>` returned 204, the integration went back to its one
  original connection, and the page's account chip returned to `Codex agungwork3@gmail.com` on the credential
  event.

## Deviations from the reference, recorded

- **The whole of the pasted file stays masked.** The reference draws the same text box for the code and the
  paste step; Rune marks the field secret, so the dots are a Rune-only presentation choice, not a different
  value.
- **No model chooser follows the paste.** The reference opens the model picker after a login; here the picker is
  reachable from the page and the toast is what confirms. 
- **The server owns parsing and refusal.** Rune sends the text and prints the server's message; the checks in
  `importCodexAuth` are not reimplemented on the client.
