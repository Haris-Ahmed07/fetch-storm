# Security policy

## Supported versions

| Version | Supported |
|---|---|
| 0.1.x | Yes |

## Report a vulnerability

Do not open a public issue.

1. Use GitHub private vulnerability reporting: open the Security tab of the repository and choose "Report a vulnerability".
2. Or email haris.14787@gmail.com.

Include the version, your OS, the steps to reproduce, and the impact you see.

The goal is to reply within 7 days and to ship a fix for a confirmed issue within 30 days. This is a goal, not a guarantee. FetchStorm is maintained by one person.

## Design notes

- FetchStorm has no telemetry and no account. The only requests it makes by its own choice are the downloads you start and a check of the GitHub releases API for a new version.
- The browser bridge listens on `127.0.0.1` only, on the first free port from 51735 to 51744. It accepts a request with a browser extension Origin. It also accepts a request with no Origin and `Sec-Fetch-Site: none`, which Chrome sends for extensions. A web page sends a web Origin or a cross-site mark, so the bridge refuses it. A browser must also pair: the user allows it in the app window, and the browser gets a random token. Every route except `/hello` and `/pair` needs that token in the `X-FetchStorm-Token` header. The app saves only a hash of each token.
- The phone remote is off by default. When on, it listens on the port you set (default 51736) and accepts only LAN addresses. It needs a PIN. Repeated wrong PINs lock out the client address for 5 minutes.
- The browser login option passes the `--cookies-from-browser` flag to yt-dlp, which runs on your machine.
