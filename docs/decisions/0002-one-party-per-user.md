# 0002: One party per user

Status: Accepted

## Context

A party is a household: its members share quests, a feed and a chronicle. Supporting
membership in several parties would add a party switcher to the app and a party scope
to every API call.

## Decision

A user belongs to exactly one party at a time. Users join a party through an invite code.

## Consequences

- API paths can derive the party from the authenticated user.
- Supporting several parties later needs a schema migration and API changes.
