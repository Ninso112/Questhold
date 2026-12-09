# SPDX-FileCopyrightText: 2026 Questhold contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# Sample chore for the narrative style preview.
preview-chore = Take out the trash
preview-chore-details = The bin in the kitchen is full and starts to smell.

# Nightly chronicle when the AI is unavailable. $heroes is a list of names, $count the quests done.
chronicle-fallback = Today's heroes: { $heroes }. { $count ->
    [one] One quest
   *[other] { $count } quests
} done, and the chronicle closes its pages with a satisfied rustle.
chronicle-empty = A quiet day in the realm. The quest board is already sharpening its pencils for tomorrow.
# Sample day for the chronicle preview; $name is the person asking.
preview-chronicle-quest = Water the plants

# Hero description when the AI is unavailable. $completed and $helped are counts, $favorite a chore.
hero-fallback = { $name } has completed { $completed ->
    [one] one quest
   *[other] { $completed } quests
} and helped with { $helped } more. Favourite deed: { $favorite }.
hero-fallback-new = { $name } is just setting out. The first quest is waiting!

# Weekly bosses when the AI is unavailable.
boss-1-name = The Dust Dragon
boss-1-description = It sleeps on top of the wardrobe and sneezes clouds of dust over the realm.
boss-1-defeat = The Dust Dragon flees, leaving behind nothing but gleaming shelves.
boss-2-name = The Laundry Hydra
boss-2-description = Wash one sock and two more appear. Only a united party can tame its heaps.
boss-2-defeat = Folded, sorted and put away: the Laundry Hydra has lost all its heads.
boss-3-name = The Crumb Goblin
boss-3-description = It hides under the sofa and scatters crumbs wherever heroes have just swept.
boss-3-defeat = The Crumb Goblin packs its last crumb and leaves the house for good.
boss-4-name = The Dish Golem
boss-4-description = A tower of plates and pots rises from the sink and demands to be washed.
boss-4-defeat = Plate by plate, the Dish Golem crumbles into a clean, quiet cupboard.
boss-5-name = The Weed Warlock
boss-5-description = It casts its green spells across the garden and the balcony boxes.
boss-5-defeat = The Weed Warlock's spells wilt; the garden is free again.
boss-6-name = The Clutter Kraken
boss-6-description = Its tentacles reach into every drawer and pile things on every chair.
boss-6-defeat = Everything back in its place: the Clutter Kraken sinks back into the deep.

# Weekly review when the AI is unavailable. $xp and $count are numbers, $heroes a list of names.
weekly-fallback = This week the party earned { $xp } XP with { $count ->
    [one] one quest
   *[other] { $count } quests
}. Heroes of the week: { $heroes }.
weekly-empty = A quiet week in the realm. Next week's quests are already lining up.

# Campaign chapters when the AI is unavailable.
chapter-1-title = The Lost Spoon
chapter-1-text = Rumour has it that the realm's last clean spoon is hidden somewhere beyond the kitchen. The heroes set out together, armed with sponges and courage. At the edge of the counter, a mountain of dishes blocks the way.
chapter-2-title = The Mountain of Dishes
chapter-2-text = Plate by plate, the heroes conquer the mountain, and from its top they see the Laundry Marshes glittering in the distance. Something rustles in the heaps of socks down there.
chapter-3-title = The Laundry Marshes
chapter-3-text = The marshes are full of lonely socks searching for their partners. The heroes reunite them, one pair at a time, and a grateful sock points them towards the Dusty Library.
chapter-4-title = The Dusty Library
chapter-4-text = Ancient shelves hold books nobody has read in years, and dust that makes even dragons sneeze. Behind the last shelf, the heroes find a map to a garden nobody remembers.
chapter-5-title = The Forgotten Garden
chapter-5-text = Weeds have taken over, but the heroes know: no garden stays wild for long when a party works together. Among the flowers they find a new door, and behind it a new adventure waits.
