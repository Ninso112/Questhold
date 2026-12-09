# 0004: Authentication and registration

Status: Accepted

## Context

Questhold is self-hosted by households. There is no mail server, sign-up must not be open to the
internet by default, and the Android app must stay signed in for months.

## Decision

- Sign-in with **username or email** plus password. Username is required, email is optional.
  Passwords are hashed with Argon2id (OWASP parameters); minimum length 10 characters.
- **Access token:** JWT (HS256, secret from configuration), lifetime 15 minutes, claims `sub`
  (user id) and `exp` only. Party and role are always read from the database, so role changes
  apply immediately.
- **Refresh token:** opaque random 256-bit value, stored as SHA-256 hash, lifetime 90 days,
  **rotated on every use**. Tokens of one sign-in form a family; reusing an already rotated token
  revokes the whole family (theft detection), except within 30 seconds of the rotation while the
  new token is still unused: a client whose answer got lost then gets a new pair and the unused token
  is revoked. Logout revokes the family.
- **Registration** requires one of:
  - an invite code: the new user joins that party as `member`;
  - the one-time **setup code** printed by the installer, valid only while the server has no users:
    the first user signs up without a party and creates one;
  - open registration, if the operator enables it (`QUESTHOLD_OPEN_REGISTRATION=true`, default false).
- **Forgotten password:** a party admin creates a one-time reset code (valid 24 hours) for a member
  and hands it over in person. The member sets a new password with it; all their refresh tokens are
  revoked. The server never sends email.
- Login, registration and reset endpoints are rate-limited per IP and per account (HTTP 429).

## Consequences

- No SMTP setup for self-hosters.
- A party whose only admin forgets the password needs the operator (CLI command on the server,
  planned with the installer in phase 9).
- Clients must handle 401 by refreshing once and then sending the user to the login screen.
