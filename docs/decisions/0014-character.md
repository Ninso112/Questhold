# 0014: Character: classes, items and pets

Status: Accepted

## Context

Levels and gold ([ADR 0012](0012-heroes.md)) need things that make a character one's own: what kind
of hero someone is, things to collect and show, and a companion that reacts to the party's effort.
All of it is cosmetic: nothing here changes XP or makes chores harder for anyone.

## Decision

- **Categories and classes.** The AI sorts every quest into a category when it writes the story
  (`kitchen`, `cleaning`, `laundry`, `garden`, `shopping`, `repairs`, `care`, `paperwork`,
  `other`); without AI it stays `other`. A member's class follows from their deeds of the last
  60 days: the leading category with at least five deeds and 40 % of them gives the class
  (`alchemist`, `paladin`, `weaver`, `druid`, `merchant`, `artificer`, `cleric`, `scribe`),
  otherwise `adventurer`. The class appears in the profile and in the AI texts about the hero.
- **Items.** A fixed catalogue in the server (emoji, rarity, where it comes from, a price for shop
  items), with names and descriptions translated by the server (`GET /items`). Completing a quest
  may drop an item for the completer; the chance grows with the difficulty and for cursed quests,
  legendary items drop only from epic quests. An item already owned turns into its value in gold.
  Shop items are bought with gold. Each member shows up to three items in their profile. A rare
  or better find appears in the feed (`item_found`).
- **Pets.** A member can adopt one companion (species and name, renaming allowed; *since v0.2.0
  the species is fixed once adopted, audit B5, as species bonuses invited switching*). It grows with
  the member's level (baby, young, adult, legendary). Its mood follows the party: how many days
  since anyone in the party completed a quest (happy, content, sad, neglected); feeding it for
  gold keeps it one mood better for two days, at most a week ahead. A sad pet is a nudge, never a
  punishment: nothing is lost.

## Consequences

- Migration `0007_character`: `inventory`, `pets`, column `quests.category`.
- The quest story prompt asks for the category; old quests stay `other`.
- Randomness for drops comes from the `rand` crate the server already uses.
