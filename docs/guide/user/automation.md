# Automation

Part of the [Open Record user guide](../user-guide.md).

**Settings > Automation** holds **rules**. A rule says: IF this happens, THEN do
that, ELSE do something else. Rules also run while the window is hidden.

## Make a rule

**New rule** opens the editor.

- **IF**: add conditions and choose how they are joined: all of them (AND), at
  least one (OR) or none (NOT). A group in a group joins its own. Beside each
  condition the page says if it is met now, before the rule is saved.
- **THEN**: the steps, done one after another when the conditions become met.
- **ELSE**: the steps when they stop being met. It can stay empty.
- **Not** turns a condition round. **For at least** asks that it lasted that many
  seconds.

A rule without a condition is a **macro**: it runs when you press **Run**, or from
another rule.

| Condition | Met |
|---|---|
| Scene on air | while the scene is on air on that canvas |
| Stream, Recording | while the stream is live, reconnecting or has a channel that stopped; while the main recording runs or is paused; those of sources do not count |
| Source on air, Source shown in its scene | while the source is visible, on air or not |
| Video ended | once a video or a playlist that does not loop has shown its last picture, while its scene still shows it. While you record or stream, only one that goes out or is alone on a display counts, not the preview |
| Sound level | while an input, a bus or a track is above or below a level. Below -40 dB for 3 seconds is a silence |
| Window in front | while a window of the program is in front, or one whose title contains a text |
| Program is running | while it runs |
| Program starts, Program ends | at that moment. The other conditions are read then: if they are not met, ELSE runs |
| Time of day, Date | between two times on the days you choose, or between two dates |
| Variable | while its value is, is more than or is less than another |

| Step | Does |
|---|---|
| Show on the second display | shows a scene alone on the display where you show one, without putting it on air |
| Change scene | puts a scene on air, with the transition of the canvas. In studio mode the Preview stays as it is |
| Show or hide a source | also on air, in studio mode |
| Turn a filter on or off, Set a filter | the second gives back the settings the filter had when you chose it |
| Set a volume, Mute or unmute | on an input, a bus or a track |
| Start recording, Stop recording, Go Live, End Live, Save a clip | as the buttons do |
| Check before going live | look at the channels, the files, and the disk, and tell you |
| Wait | before the next step, up to a day |
| Run another rule | its THEN steps if its conditions are met, else its ELSE steps |
| Set a variable, Add to a variable | for counters and modes |

## A recorded show that goes live by itself

**Schedule a show** asks for the video, its name, when it goes live, when it ends at
the latest and on which days, and makes its rules in a group of their own:

- it checks what it needs 10 minutes before, and tells you what is wrong;
- it puts the scene of the video on air and goes live, unless a stream runs already;
- it ends the stream once the video ended;
- it ends it at the latest time, in case the video could not be read.

**Check now**, at the top of the page, makes the same check when you want: the channels
that are on have a key and their server answers, the files of the videos are there,
something is heard, and the disk has room. Nothing goes live and no key is sent. A
server that takes only SRT is not asked.

The rules that end the stream leave a stream that shows another scene alone. Schedule it again under
the same name to replace it, or turn its group off to skip it. To make the rules
yourself:

1. Put the video alone in a scene, with **Loop** off.
2. Rule 1: IF **Time of day** is from 19:00 to 19:01, THEN **Change scene**, **Go Live**.
3. Rule 2: IF **Video ended** AND **Stream** is live, THEN **Wait** a few seconds, **End Live**.
4. Rule 3, in case the video cannot be read: IF **Time of day** is after the latest end, THEN **End Live**.

The video starts from its beginning with the stream. Open Record must be open, the computer
awake, and the channels on. Try it once on a private stream first.

A rule waits for a **change**. With **Also check at the start** it runs once as Open
Record starts, or as you turn the rule on. **Least time between two runs** keeps a rule
from running too often: what is true at the end of that time counts.

## Good to know

- Give several rules the same **group** to turn them on and off together.
- **Last runs** says when each rule ran, why, and at which step it stopped if something
  was missing. It is kept until you close Open Record.
- A rule that runs without end is turned off and a notification says so.
- Rules that name a scene belong to its scene collection. They rest while another one is
  open.
- What a rule changes is not in **Undo**.
- After a start in [safe mode](recovery.md) no rule runs by itself.
- **Export** writes all the rules in one file, with the names of the programs, scenes,
  sources and sounds they use. **Import** adds those of a file. They are off until you turn
  them on.

## Limits

- Conditions on programs and windows work on Windows only.
- A program without a window is seen up to 5 seconds after it starts or ends.
- For an app of the Microsoft Store, use the title of its window: its program is one of
  Windows.
