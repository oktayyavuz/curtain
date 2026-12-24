# Curtain

[Türkçe](README.tr.md)

A video player for the Linux desktop. When you open it, the video you left off is waiting on its own frame; one click and it continues.

![Home screen](ekran/ana.png)

- Opens files, folders and web addresses, or just drop them on the window.
- Resumes where you left off. Recently watched videos stay on the home screen.
- Opening a folder shows the episodes with thumbnails: watched ones are marked, the one you are on comes first.
- When a video ends it starts over; in a folder it moves on to the next episode ("Episode 2" comes before "Episode 10"). `L` repeats the video or the folder, and both defaults can be changed in the settings.
- Finds `.srt`, `.ass` and `.vtt` subtitles next to the video. Letters in old Turkish subtitles (windows-1254) are not garbled.
- Shows two subtitles at once; colour, size, position, dark background and delay are adjustable.
- Night mode tames sudden loud sounds and brings speech forward. Volume goes up to 150%.
- The audio and subtitles you choose in one episode apply to the rest of the series.
- Saves a selected range to a separate file and leaves the original untouched.
- Decodes on the graphics card and falls back to the CPU. The info panel says which one is in use.
- Frame previews on the seek bar, chapter marks, A-B repeat, speed, frame stepping, screenshots.
- Works with media keys and the desktop's media controls; the screen stays awake during playback.

The interface is in Turkish.

![Folder view](ekran/klasor.png)

![Playback and frame preview](ekran/oynatma.png)

## Installation

With the prebuilt package, on an up-to-date Arch or CachyOS:

```sh
curl -L https://github.com/oktayyavuz/curtain/releases/latest/download/curtain-x86_64.tar.gz | tar xz
./curtain/kur.sh
```

`mpv` must be installed. To build from source: `sudo pacman -S --needed rust mpv`. Saving clips also needs `ffmpeg`.

```sh
./kur.sh                # builds and installs under ~/.local
./kur.sh --varsayilan   # also makes Curtain the default for videos
```

Building needs about 2 GB of free space, which is released when the installation finishes.

To install it as a package: `cd paket && makepkg -si`

## Usage

```sh
curtain "Episode 1.mkv"
curtain ~/Videos/Series          # episode list
curtain https://example.com/a.mp4
```

Press `?` in the player for all shortcuts. The letter keys follow the Turkish keyboard layout. The ones you need most:

| Key | Action |
| --- | --- |
| Space, arrow keys | Pause, seek |
| `Ctrl` + arrow keys | Seek 10 seconds |
| `L` | Repeat: off, this video, folder |
| `F` `T` | Full screen, mini window |
| `V` `C` | Change the subtitles, the second subtitles |
| `Z` `X` | Subtitle delay; with `Shift`, audio delay |
| `A` | Night mode |
| `Ö` `Ç` | One frame back, forward |
| `Ğ` `Ü` | Slower, faster |
| `R` | A-B repeat: start, end, clear |
| `E` | Save the range to a file |
| `S` | Screenshot |

In the folder view, arrow keys move, `Enter` plays and `W` toggles the watched mark. Clicking the video pauses it, double-clicking toggles full screen, and the wheel changes the volume.

![Subtitles and audio](ekran/altyazi.png)

## Settings

From the slider icon. The file is `~/.config/curtain/ayarlar.toml`:

| Key | Default | What it does |
| --- | --- | --- |
| `hareketi_azalt` | `false` | Turns transitions off; already off if animations are disabled in Plasma |
| `tek_pencere` | `true` | New files go to the open window |
| `kaldigin_yerden` | `true` | Resumes videos where you left off |
| `tek_video_bitince` | `"bastan"` | A single video starts over when it ends; `"dur"`: waits on the last frame |
| `bolum_bitince` | `"siradaki"` | An episode in a folder is followed by the next; or `"bastan"` (start over), `"dur"` (stop) |
| `gecmis_tut` | `true` | Keeps what you watched and its frames |
| `donanim_cozme` | `true` | Decodes on the graphics card |
| `tercih_dili` | `"tr"` | Preferred subtitle and audio language |
| `gece_modu` | `false` | Evens out the sound |
| `altyazi_rengi` | `"beyaz"` | Subtitle colour: `"beyaz"` (white), `"krem"` (cream), `"sari"` (yellow), `"mavi"` (blue) |
| `altyazi_zemini` | `false` | Dark box behind the text |
| `altyazi_zorla` | `false` | Applies your colour to subtitles with their own styling (ASS) too |
| `kesit_klasoru` | `""` | Clips; if empty, Videolar/Curtain (your videos folder) |
| `goruntu_klasoru` | `""` | Screenshots; if empty, Resimler/Curtain (your pictures folder) |
| `cizim` | `"opengl"` | `"yazilim"`: draws with the CPU. Used automatically if OpenGL does not open |

The history is in `~/.local/state/curtain` and frames taken from videos are in `~/.cache/curtain`; neither leaves your computer.

When the last episode in a folder ends, the episode list opens. If a file you open on its own has other episodes of the same series next to it, it counts as an episode too.

When updating from 1.0, your settings and history are kept; `siradakine_gec = false` becomes `bolum_bitince = "dur"`.

## Uninstalling

```sh
./kaldir.sh            # the program
./kaldir.sh --hepsi    # settings and history too
```

If you installed with `--varsayilan`, your previous player is restored.

## Known limits

- Keeping the mini window on top works on KDE Plasma and X11. On other Wayland desktops the button is hidden, because apps cannot ask for it there.
- Web addresses have no frame preview or clips, and they do not start over by themselves; use `L` to repeat them.
- Jumping back to the start on repeat takes up to about 50 milliseconds.
- Clips do not include subtitles. A "Hızlı" (fast) clip starts at the nearest keyframe; "Tam yerinden" (exact) can wash out colours in HDR video.
- The folder view does not look into subfolders.
- Image-based subtitles such as PGS cannot be recoloured or used as the second subtitles.
- Addresses from video sites need `yt-dlp`.
- No DVD or Blu-ray menus.

## License

GPL-3.0-or-later. Playback by [mpv](https://mpv.io), interface built with [Slint](https://slint.dev). The Onest font comes under the SIL Open Font License.
