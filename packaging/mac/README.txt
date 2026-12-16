Motif for macOS
===============

Install
-------
1. Drag Motif into the Applications folder.
2. Open Applications, Control-click Motif and choose Open, then Open again.
   (This is needed once. The app is not yet signed with an Apple
   Developer ID, so macOS asks before it opens it the first time.)

   If macOS says Motif "is damaged" or offers only "Move to Bin", open
   Terminal and run:

       xattr -dr com.apple.quarantine /Applications/Motif.app

   then open Motif again. On macOS 15 or later you can also go to
   System Settings > Privacy & Security and click "Open Anyway".

Runs on Apple silicon and Intel Macs, macOS 12 or later.

Language models
---------------
The AI partner uses the providers you attach in Motif > Settings... (Cmd-,).
Paste a Claude key there and Save; Motif keeps it in this Mac's Keychain.
Keys and settings do not travel with the app, so each Mac needs its own.

The motif command
-----------------
The command-line tool is inside the app. To use it from Terminal:

    sudo ln -sf /Applications/Motif.app/Contents/Resources/bin/motif /usr/local/bin/motif
