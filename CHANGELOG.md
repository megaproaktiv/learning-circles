# Changelog

All notable changes to Learning Circles are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.1] - 2026-12-05

### Changed

- The logo at the top of the window is now the app icon.
- Settings shows a link to new versions and help on GitHub, next to the version number.

### Added

- A "First start" guide inside both downloads. It explains how to open the unsigned app the first time: "Open Anyway" on a Mac, "Run anyway" in Windows SmartScreen.

## [0.1.0] - 2026-12-05

The first release.

### Learning with cards and circles

- Index cards of three kinds:
  - question and answer
  - multiple choice, with shuffled choices that keep labels like A) or 1. in order
  - match pairs
- Cards with pictures, shown at 1×, 2× or 4× size. Text always fits on the card.
- Repeat circles following Tony Buzan's review schedule: Learn now, 10 minutes, 1 day, 1 week, 1 month, 6 months, Learned. A card in the 6-month circle counts as fully learned.
- Learning sessions:
  - a clock of up to 60 minutes
  - "Card 3 of 20" and the time left in the card's header
  - answered cards wait in the centre until you end learning
  - a 10-minute break afterwards
- Go back and forth through the cards of a learning session with Previous / Next or the arrow keys, and answer a card again.
- The blurred background behind the card while you learn, so only the card counts.
- "Last session" with its date and time, and a "Next day" button that moves everything one day on.
- Several card sets in an archive.

### Mind maps

- A mind map for every card set, and an optional small mind map for every card.
- Headlines, named branches and titled connections.
- Cards attached to headlines.
- "Learn all these cards" for a headline and everything under it.
- A timer for each headline.
- Practice exam headlines:
  - they take only multiple choice cards
  - learning them is always a practice exam
  - the exam ends after the last question or when the timer runs out, and the result is shown

### Practice exams

- Practice exam mode for a card set:
  - only multiple choice cards, in random order
  - no answers shown while you go
  - the result at the end ("14 right out of 15")
  - a Yes / No list where each card can be opened for review
- Every practice exam is kept under Statistics › Practice exams, where you can open it again.

### Statistics, search, import and export

- Statistics for every card: last answer, time taken, average time, right / wrong counts. You can sort and filter them, and long lists are split into pages.
- A card list view that searches headlines, questions, answers, choices and pairs.
- Export and import of a card set as a `.cl` file (a zip with the cards, mind maps and pictures, without statistics).
- Export of a card set as a PDF: all questions first, then all answers from a new page.

### AI assistant

- A built-in MCP server, either inside the window (`http://127.0.0.1:47821/mcp`) or as `learning-circles --mcp`. Assistants can manage sets, cards, mind maps, practice exam headlines and the next-day step, and read practice exam results.
- Changes made by an assistant show up in the open window, and are merged safely with your own changes.

### Packages

- An app icon: the repeat circles as coloured rings with an index card in the centre. It is used for the Mac app, the Windows program, and the window and task bar.
- macOS disk image for Apple silicon and Intel Macs (macOS 11 or later).
- Windows zip for 64-bit Windows 10 and 11.

[Unreleased]: https://github.com/megaproaktiv/learning-circles/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/megaproaktiv/learning-circles/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/megaproaktiv/learning-circles/releases/tag/v0.1.0
