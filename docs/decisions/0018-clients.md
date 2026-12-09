# 0018: Clients: widget, read aloud, calendar link, kitchen board and monthly statistics

Status: Accepted

## Context

Questhold is used on the phone only. Households also want their chores on the home screen, in
the calendar they already use, on a tablet on the kitchen wall, read aloud, and a look back over
the months. None of this should need a new login, a new library or a second web application.

## Decision

- **Widget.** A home-screen widget (plain `AppWidgetProvider` and `RemoteViews`, no new library)
  lists up to three open quests of the member from the app's cache: theirs or unassigned, due
  first. Its check button completes a quest the same way the app does, through the offline queue.
  It is updated when the cache changes and every 30 minutes.
- **Read aloud.** Quest stories and chronicle entries have a button that reads them with the
  device's text-to-speech in the app's language. No server part.
- **Private link.** A member can create a secret link (256 random bits; the server keeps only its
  SHA-256). It opens two read-only views of the member's party, without login:
  - `/calendar/{token}.ics`, an iCalendar subscription of the party's open quests with a due date
    (all-day without a time; with one, 30 minutes from the due time);
  - `/board/{token}`, a small HTML page for a kitchen tablet, in the member's language: quests
    due today or overdue, the boss, the shopping list and the current event, reloading every
    minute. It shows, it does not change anything: completing still needs the app.
  Creating a new link replaces the old one; the member can also switch it off. The link is shown
  once, at creation. The link belongs to the party it was made in: after leaving, it shows nothing.
- **Monthly statistics.** `GET /party/stats/monthly` returns, for the last 1 to 24 months, each
  member's XP and completed quests and the party's completed quests per category. Months are
  counted in UTC; a completion in the first hours of a month in a time zone far from UTC may land
  in the month before. The app draws the charts itself.

## Consequences

- Anyone with the link can read the party's open quests and shopping list, so the app says so
  when it shows the link, and switching it off or renewing it takes effect at once.
- The board and the calendar are the only pages the server renders; they use no script and no
  outside resources.
