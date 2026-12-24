# The drum

**Identified:** Rythmagica TDC10, the 10-inch model. USB `1a86:1004`, product name
"Rythmagica TDC10 Keyboard", handled by the kernel as an ordinary keyboard.

It sends `D F J K` for left rim, left centre, right centre, right rim, going by the taiko bindings
in your osu! profile, which are also the defaults here. If a zone does nothing, use *change* on the
Controller page and hit it.

> **Not yet tested by hand.** The drum was detected on this machine, but nobody has struck it while
> this app was running. All input so far was simulated. The Controller page is the first thing to try.

## What is known about it

From a [hands-on review](https://note.com/kirumi_shibu/n/n2e0d222159d5),
[a comparison](https://taiko.ac/pages/compare-drums) and the
[maker's page](https://www.rythmagica.net/products/pro-taiko-drum-controller):

- Polling was raised to 1000 Hz by firmware update.
- The rim sensors reach inward, so centre hits near the edge can register as rim. This was the
  reviewer's main complaint.
- Sensitivity is adjustable per zone in the TDC Mate phone app. The app here never changes it.
- The bundled stand gives about 40°; the arcade drum is nearer 55°.
- It also has console modes. In those it appears as a game pad, and buttons can be bound here too.

## Reading the test page

| Shown | Meaning |
|---|---|
| Ring around a dot, same row | The zone fired twice within 45 ms. One stick cannot do that on purpose. |
| Ring around a dot, rows next to each other | Centre and rim of one side within 18 ms: probably one hit, two sensors. |
| Left and right together | Not flagged. That is a large note. |

These are the raw signals. What your hands did is a separate question, so the page says "possible".

**If you see double triggers:** loosen your grip and test again. If they stay, lower that zone a
little in TDC Mate. **If you see crossed zones:** aim nearer the middle of each half, hit lighter,
or lower rim sensitivity.

Nothing is filtered. A repeat filter exists under *Bindings*, off by default, because it can also
swallow real fast strokes.

## Calibration

*Sound* first: tap along to 28 clicks. The offset is the average of your taps without outliers. It is
only applied if there were at least 12 and they were consistent. *Picture* does the same with a
closing ring and no sound. Both can be typed in by hand, and repeated whenever you change speakers.

Calibration includes your own habit of tapping slightly early or late. That is fine: it is the same
habit you play with.
