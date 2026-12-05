<img src="assets/icon-256.png" width="96" alt="Learning Circles icon" align="right">

# Learning Circles

Learning Circles is a desktop app for learning with index cards, repeat circles and mind maps. It follows the learning method Tony Buzan described: learn in short sessions, repeat at growing intervals, and organise what you learn as mind maps.

![The repeat circles](docs/circles.png)

- **Index cards:** question and answer cards, multiple choice cards, and cards where you match pairs. Cards can have pictures and their own small mind map.
- **Repeat circles:** every card sits in a circle that says when you see it again: 10 minutes, 1 day, 1 week, 1 month, 6 months, then learned.
- **Mind maps:** each card set has a mind map. You attach cards to its headlines and can learn a whole branch at once.
- **Practice exams:** multiple choice questions in random order, with no answers shown. At the end you get a result like "14 right out of 15", and every exam is kept.
- **Statistics, search, import and export:** see every answer and how long it took, search all cards, share a set as a `.cl` file, or print it as a PDF.
- **AI assistant:** an AI assistant such as Claude can create and change your cards and mind maps over MCP.

Your cards stay on your computer. They are kept in `~/Library/Application Support/LearningCircles` on a Mac, or `%APPDATA%\LearningCircles` on Windows.

---

## Tony Buzan's learning method

Tony Buzan (1942–2019) was a British author and educational consultant. He made Mind Mapping widely known through *Use Your Head* (1974) and *The Mind Map Book*. His method rests on three ideas, and Learning Circles is built around them.

### 1. Learn in short periods, then take a break

Buzan observed that people remember best what comes at the **beginning** and the **end** of a learning period, and the middle least. Short periods have more beginnings and ends, and breaks let the new material settle. He recommended periods of about 20 to 50 minutes with a short break after each.

**In the app:** *Start learning* starts the clock (60 minutes at most; you choose the length in Settings). When you end learning, or the clock runs out, a 10-minute break follows and the app waits until it is over.

### 2. Repeat at growing intervals

What you have just learned fades quickly unless you go over it again. Buzan's review schedule repeats new material at growing intervals:

| Repeat after | then | then | then | then |
|---|---|---|---|---|
| **10 minutes** | **1 day** | **1 week** | **1 month** | **6 months** |

Each repeat is short, because you are only refreshing what you already know. After the last one, the material is in long-term memory.

**In the app:** these intervals are the **circles**. A card you know moves out one circle. A card you don't know goes back to the centre (*Learn now*). A card in the 6-month circle counts as fully learned; that circle is only for keeping it fresh.

### 3. Organise knowledge as a mind map

A mind map puts the topic in the **centre**. **Main branches** go out from it, one for each big theme, and each branch splits into smaller ones. Buzan's guidelines:

- Use **one key word** per line or headline, not sentences.
- Use **colours**: each main branch has its own.
- Draw **curved branches** that are thick near the centre and thin further out.
- Use **pictures** where you can.
- Draw **connections** between related ideas on different branches.

Because a mind map shows how ideas belong together, it is easier to remember than a list. Drawing it from memory is a good test of whether you really know a subject.

**In the app:** every card set has a mind map with its name in the centre. Every card can also have its own small mind map. When such a card is asked, you draw that map on paper and then check it against the card.

---

## How to use the cards

![Learning a card](docs/learning.png)

1. **Make cards.** Click *+ New card*. Give the card a headline, a question and an answer. Choose the kind of card:
   - **Question and answer:** you answer in your head, then flip the card.
   - **Multiple choice:** tick every right choice. The choices are shuffled every time, but labels like *A)* or *1.* stay in order.
   - **Match pairs:** join each item on the left to the item that belongs to it on the right.

   A card can show a picture: copy one, then click *Insert picture* in the card editor. It can be shown at 1×, 2× or 4× size.
2. **Choose what to learn.** New cards wait in the stack on the left. Drag them into the centre circle *Learn now*, or tick them and use *Select new*.
3. **Start learning.** Click *▶ Start learning*. Cards that are due to be repeated join *Learn now* by themselves. The card header shows *Card 3 of 20* and the time left.
4. **Answer.** Flip the card (Space), compare, then click *✔ Yes, I have it* or *✖ I do not*.
   - Answered cards wait in the lower half of the centre until you end learning.
   - Use *‹ Previous card* and *Next card ›* (or the arrow keys) to go back and forth. You can answer a card again.
5. **End learning.** The answered cards move to their next circle and the 10-minute break starts. When a card's time comes, a red dot shows it is due.
6. **Next day.** *Next day ›* moves everything one day on. It is useful when you learn on paper as well, or want to catch up.

**Other tools**

- **Statistics** (the bar chart): every card with its last answer, the time it took, the average time, and how often you were right or wrong.
- **Card list:** search every word on all cards and click a result to study it.
- **Archive:** keep several card sets and switch between them.
- **Import / Export:**
  - *Export .cl* saves a set (cards, mind maps and pictures, without your statistics) to share it.
  - *Import .cl* opens one.
  - *Export PDF* prints all questions first, then all answers on new pages, so you can practise on paper.

### Practice exams

![A practice exam result](docs/exam-result.png)

A practice exam asks **multiple choice cards only**, in a **random order**. You don't see whether an answer is right until the end. Then you get your result, like *14 right out of 15*, with every question marked **Yes** or **No**. Click a question to see your answer next to the right one. Every exam is kept under *Statistics › Practice exams*, where you can open it again.

There are two ways to start one:

- **For a whole card set:** turn on *Settings › Practice exam mode*.
- **For one topic:** use a practice exam headline in the mind map (see below). No setting is needed.

## How to use mind maps

![A mind map with a practice exam headline](docs/mindmap.png)

Open the set's mind map with *Mind map* at the top, or double-click the centre of the circles.

- **Headlines:** double-click empty space to add a headline. Drag a headline to move it together with everything under it. Double-click a headline to rename it.
- **Branches and connections:** right-click a headline to name the branch leading to it, or to connect it to another headline. Connections are dashed arrows with a title.
- **Cards on headlines:** drag cards from the strip at the top onto a headline.
- **Learn a branch:** right-click a headline and choose *▶ Learn all these cards*. Every card of that headline and of the headlines under it is asked, one after the other.
- **Timer:** right-click a headline and choose *Timer* to give learning its cards its own time limit.
- **Practice exam headline:** right-click a headline and choose *Make it a practice exam headline*.
  - It then takes only multiple choice cards.
  - Learning it is always a practice exam.
  - The exam ends after the last question, or when its timer runs out, and the result is shown straight away.
- **A card's own mind map:** in a card, click *Add mind map*. When the card is asked, you draw this map on paper and then check it.

## Connect an AI assistant (optional)

Learning Circles has a built-in MCP server. An AI assistant connected to it can make card sets, cards and mind maps, answer cards, and read your practice exam results.

- **Inside the app:** turn it on in *Settings › Connect an AI assistant*. It then listens on `http://127.0.0.1:47821/mcp`, on your own computer only.
- **Started by the assistant:** use the program with the argument `--mcp`. Settings has a button that copies a ready-made configuration.

Changes the assistant makes show up in the open window within a second.

### Configuring for Claude Desktop 

Claude Desktop needs to connect to the HTTP endpoint. 
Its config file starts local servers as commands, so you need a small bridge between the two. 
Put this in ~/Library/Application Support/Claude/claude_desktop_config.json:

```json
{
  "mcpServers": {
    "learning-circles": {
      "command": "npx",
      "args": ["-y", "mcp-remote", "http://127.0.0.1:47821/mcp"]
    }
  }
}
```

---

## Install

### macOS (Apple silicon and Intel, macOS 11 or later)

1. Open `LearningCircles-0.1.0-macos.dmg` and drag **Learning Circles** into **Applications**.
2. The app is not notarised by Apple, so the first start needs one extra step:
   - **macOS 14 or earlier:** right-click the app and choose **Open**, then **Open** again.
   - **macOS 15 or later:** open it once. Then go to *System Settings › Privacy & Security* and click **Open Anyway**.

### Windows (Windows 10 or 11, 64-bit)

1. Unzip `LearningCircles-0.1.0-windows-x64.zip`.
2. Start **Learning Circles.exe**.
3. If Windows SmartScreen warns about an unknown publisher, click **More info › Run anyway**.

The app draws with OpenGL, which any normal graphics driver provides.

## Build it yourself

You need [Rust](https://rustup.rs).

```sh
cargo build --release          # the app for this computer: target/release/learning-circles
cargo test --release           # the tests
sh packaging/package-macos.sh  # dist/LearningCircles-<version>-macos.dmg (on a Mac)
sh packaging/package-windows.sh  # dist/LearningCircles-<version>-windows-x64.zip
```

The macOS package needs `rustup target add x86_64-apple-darwin`. The icon (`assets/`) is drawn by `python3 packaging/make_icon.py`. The Windows package needs `rustup target add x86_64-pc-windows-gnu` and MinGW-w64 (`brew install mingw-w64` on a Mac).

Learning Circles is an independent app. It is not affiliated with or endorsed by Tony Buzan's estate or the Buzan organisation. "Mind Map" may be a trademark of its owners.
