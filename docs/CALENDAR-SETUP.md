# Connecting Google and Microsoft calendars directly

Wisp signs in to Google Calendar and Outlook / Microsoft 365 directly, in
your browser, with read-only access. To do that, Google and Microsoft need
an **app registration**: a public ID that says "this is Wisp".

- **Official Wisp releases** include the registrations once the maintainer
  adds them (see [For maintainers](#for-maintainers)). Then you just click
  **Connect Google Calendar** or **Connect Outlook / Microsoft 365**.
- **Other builds** (built from source, or a release without them) ask
  for your own registration the first time. It's free and takes about five
  minutes. Wisp keeps it in the system keychain.

Wisp never sees your password. It receives a token that can only read your
calendars, and keeps it in the system keychain. **Disconnect** in Settings →
Calendars deletes it and the synced events.

## Google Calendar

1. Open <https://console.cloud.google.com/> and create a project (for
   example "Wisp").
2. **APIs & Services → Library**: search for **Google Calendar API** and
   click **Enable**.
3. **Google Auth Platform** (formerly *OAuth consent screen*) → **Get
   started**: app name *Wisp*, your email as support and contact email,
   audience **External**.
4. **Data access → Add or remove scopes**: add
   `https://www.googleapis.com/auth/calendar.readonly`, then **Save**.
5. **Audience → Test users**: add each Google account you'll connect.
   While the app is in *Testing*, only these accounts can sign in, and
   Google asks them to sign in again every 7 days.
6. **Clients → Create client**: application type **Desktop app**, name
   *Wisp*, **Create**. No redirect URI is needed: Wisp listens on
   `http://127.0.0.1` on a free port, which desktop clients allow.
7. Copy the **Client ID** (ends in `.apps.googleusercontent.com`) and the
   **Client secret**. Paste both in Wisp: Settings → Calendars → **Connect
   Google Calendar**.

Google shows "Google hasn't verified this app" until the app is verified.
Choose **Continue** if it's your own registration. To remove the 7-day
sign-in and the test-user list, publish the app (**Audience → Publish
app**). Because `calendar.readonly` is a sensitive scope, Google then asks
for verification before anyone outside your test users can sign in.

## Outlook / Microsoft 365

1. Open <https://entra.microsoft.com/> → **Identity → Applications → App
   registrations → New registration**. Any Microsoft account works; a
   free personal account is enough.
2. Name *Wisp*. **Supported account types**: *Accounts in any
   organizational directory and personal Microsoft accounts*.
3. **Redirect URI**: platform **Public client/native (mobile & desktop)**,
   value `http://localhost` (exactly that: no port, no path, no trailing
   slash). Microsoft ignores the port for `localhost`, so this one entry
   covers the free port Wisp picks. Click **Register**.
4. **API permissions → Add a permission → Microsoft Graph → Delegated**:
   add **Calendars.Read** (User.Read is already there). Wisp also asks for
   `offline_access` so it can stay signed in.
5. Copy the **Application (client) ID** from **Overview** and paste it in
   Wisp: Settings → Calendars → **Connect Outlook / Microsoft 365**. There
   is no client secret; Wisp is a public client and uses PKCE.

If sign-in fails with **AADSTS7000218** ("client_secret or
client_assertion"), open **Authentication** and set **Allow public client
flows** to **Yes**. Work or school accounts may need an administrator to
approve the app ("Need admin approval").

## For maintainers

Add the registrations as GitHub Actions secrets in
`designvalue/wisp` → **Settings → Secrets and variables → Actions**:

| Secret | Value |
|---|---|
| `WISP_GOOGLE_CLIENT_ID` | Google client ID |
| `WISP_GOOGLE_CLIENT_SECRET` | Google client secret (not secret for desktop clients; Google expects it to ship in the app) |
| `WISP_MICROSOFT_CLIENT_ID` | Microsoft application (client) ID |

Every release after that includes them, so users only click Connect. For a
build on your own machine, export the same variables before building
(`pnpm tauri dev` reads them at run time too).

Before inviting other people:

- Google: publish the app and complete verification for `calendar.readonly`.
- Microsoft: optionally complete publisher verification so the consent
  screen shows a verified publisher.
