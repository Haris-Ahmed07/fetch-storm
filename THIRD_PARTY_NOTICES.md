# Third-party notices

FetchStorm ships with three helper programs.
They are separate programs. FetchStorm starts them as child processes.
FetchStorm does not link to them.

## FFmpeg (ffmpeg and ffprobe)

- License: GNU Lesser General Public License, version 2.1 or later (LGPL 2.1+).
- Copyright: the FFmpeg developers.
- Project page: https://ffmpeg.org
- Build used: LGPL "shared" builds from https://github.com/BtbN/FFmpeg-Builds
- Source code of FFmpeg: https://github.com/FFmpeg/FFmpeg
- License text: https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html

The BtbN LGPL builds do not include GPL parts or non-free parts.
The AppImage and the Windows packages include ffmpeg and ffprobe with the shared libraries of FFmpeg (libav*.so or libav*.dll files).
The Linux .deb does not include FFmpeg. It depends on the ffmpeg package of your distribution.
The exact build is set in `scripts/fetch-tools.sh`.
You can get the source code of that build from the BtbN repository and from the FFmpeg repository.

You may replace the bundled ffmpeg and ffprobe with your own build.
Put your files in the same folder as the FetchStorm program.
Replace the shared libraries together with the programs.
FetchStorm uses the files that it finds there first.

## yt-dlp

- License: The Unlicense (public domain dedication).
- Project page: https://github.com/yt-dlp/yt-dlp
- Release used: the version set in `scripts/fetch-tools.sh`.

The Unlicense text:

```
This is free and unencumbered software released into the public domain.

Anyone is free to copy, modify, publish, use, compile, sell, or
distribute this software, either in source code form or as a compiled
binary, for any purpose, commercial or non-commercial, and by any
means.

In jurisdictions that recognize copyright laws, the author or authors
of this software dedicate any and all copyright interest in the
software to the public domain. We make this dedication for the benefit
of the public at large and to the detriment of our heirs and
successors. We intend this dedication to be an overt act of
relinquishment in perpetuity of all present and future rights to this
software under copyright law.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
IN NO EVENT SHALL THE AUTHORS BE LIABLE FOR ANY CLAIM, DAMAGES OR
OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
OTHER DEALINGS IN THE SOFTWARE.

For more information, please refer to <https://unlicense.org>
```

The yt-dlp release binary bundles Python and other libraries.
Their licenses are listed at https://github.com/yt-dlp/yt-dlp#license.

## Dioxus

- License: MIT or Apache-2.0.
- Project page: https://dioxuslabs.com

## librqbit

- License: Apache-2.0.
- Project page: https://github.com/ikatson/rqbit
- FetchStorm links to this library. It runs the torrent downloads.

Other Rust crates keep their own licenses.
Run `cargo tree` to list them.
