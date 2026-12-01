# Clipboard sync between your PCs

Sync is **off by default**. When it is on, what you copy on one PC appears on the
clipboard (and in the history) of your other paired PCs on the same local network.
Nothing goes through the internet or any server.

## Pairing

1. On PC A: Settings → Clipboard → **Show a code**. A 6-digit code appears.
2. On PC B: type the code under **Pair with a code** and press **Pair**.
3. Both PCs now list each other under **Paired PCs**. Turn on **Sync with paired PCs**
   on both.

A code works for one pairing, for 5 minutes, and for at most 3 wrong attempts.
**Unpair** removes a PC on this side; unpair on both PCs to forget each other completely.

## What is sent

- Text (with its formatting) by default, up to 1 MB per copy.
- Images (up to 16 MB) and files (up to 64 files and 32 MB per copy) only if both
  switches are on. The receiving PC checks its own switches and limits and refuses
  anything else. Received files are saved in `Downloads\Samtix` and never overwrite
  an existing file.
- Copies an app marks as private, and copies from excluded apps, are never read, so they
  are never sent.

## Security design

- **Identity.** Each PC has a static X25519 key pair, created on first use and stored in
  `%APPDATA%\Samt\Samtix\clipboard_sync.bin`, encrypted with Windows DPAPI for the
  current user. The list of paired PCs (their public keys and names) is in the same file.
- **Pairing.** The code is never used as a key directly. Both PCs first run SPAKE2
  (`spake2` crate, symmetric mode), which turns the short code into a strong shared key
  without giving an eavesdropper anything to guess offline. That key is the pre-shared
  key of a `Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s` handshake (`snow` crate), which
  exchanges and authenticates both static keys and the device names. A wrong code fails
  the handshake; the PC showing the code counts the attempt and cancels the code after
  three. An attacker therefore gets three online guesses in a million.
- **Sync.** Every item is one TCP connection with a `Noise_XX_25519_ChaChaPoly_BLAKE2s`
  handshake. The sender stops before revealing its own identity unless the receiver's
  key is a paired one; the receiver drops the connection unless the sender's key is a
  paired one. Content is encrypted and authenticated (ChaCha20-Poly1305).
- **Local only.** PCs find each other with a UDP broadcast on the local subnet
  (`255.255.255.255`). Only private, link-local and loopback addresses are accepted;
  a PC answers discovery only from PCs it is paired with.
- **Limits.** Per-address rate limits on discovery (10 at once, 60 per minute) and
  connections (20 at once, 120 per minute), a send limit of 20 at once and 60 per minute,
  and size limits checked before anything is decoded.

No cryptography is implemented in Samtix itself: Noise, X25519, ChaCha20-Poly1305,
BLAKE2s and SPAKE2 all come from the `snow` and `spake2` crates.

## Ports and Windows Firewall

| Port | Protocol | Who listens | When |
|---|---|---|---|
| 47850 | UDP | `samtix.exe` | while sync is on (discovery) |
| 47851 | TCP | `samtix.exe` | while sync is on (items) |
| 47852 | UDP | `samtix-settings.exe` | while a pairing code is shown |
| 47853 | TCP | `samtix-settings.exe` | while a pairing code is shown |

The first time each program listens, Windows Firewall asks whether to allow it.
**Allow it on private networks only** (home or work), not on public networks. If you
dismissed the prompt, sync and pairing cannot receive anything; allow the app later in
Windows Security → Firewall & network protection → Allow an app through firewall, or
remove the blocking rule there.

Samtix does not add firewall rules itself, so uninstalling leaves nothing behind except
the rules Windows created when you answered the prompt (remove them in the same
Windows Security page if you like). The key file is deleted with your settings when you
choose to remove them during uninstall.

The network must allow broadcasts between the PCs (most home networks do; some
"guest" or "client isolation" Wi-Fi networks do not).
