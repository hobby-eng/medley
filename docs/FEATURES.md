# Features

<!-- Written from the command registry (src/workspaces/viewer/commands); `cargo xtask features` writes it anew. Edit the registry, not this file. -->

Every command of Medley's viewer and editor: where it is, its keys, the systems it needs, and what it does.

- [File](#file)
- [Edit](#edit)
- [View](#view)
- [Library](#library)
- [Image](#image)
- [Tools](#tools)
- [Help](#help)
- [A photo's menu](#a-photos-menu)
- [Other commands](#other-commands)

## File

### Open folder…

File menu · keys `Ctrl+O` · Linux, with the file chooser

File, Open folder… shows every file of a folder that Medley opens: photos (JPEG, PNG, WebP, TIFF, GIF, BMP, ICO, TGA, SVG drawings drawn sharp at 1024 pixels or more (a picture they name outside the file is never read), Photoshop's PSD by its merged picture, HEIF (HEIC) and AVIF where FFmpeg 7.1 or newer is installed, camera raw files by the preview the camera keeps in them, DICOM scans by their first frame, medical volumes (NIfTI, NRRD, MetaImage) by their middle slice where Medley is built with them, and fonts (TTF, OTF, TTC) by a sheet of their letters), books (EPUB, FB2, PDF, DjVu, CBZ and CBR), music and video, each with its tile; the folder tree on the left opens any folder too.

### Open file…

File menu · keys `Ctrl+Shift+O` · Linux, with the file chooser

File, Open file… opens one file: a photo in a window of its own, which closes without changing the folder or collection the main window shows; a book in the reader; a track in the player; a video in the program that plays it.

### Add photos…

File menu · keys `Ctrl+Shift+A` · Linux, with the file chooser

File, Add photos… adds chosen files to the list that shows: photos, books, music and video.

### Recent

File menu

File, Recent lists the last ten folders and photos opened in the viewer, newest first, and opens the one you choose; one that is no longer there is marked not found, with Remove from list. Clear list empties it. Settings can turn the list off. It is kept in ~/.config/medley/recent.txt for this account alone.

Also shown as: Clear list.

### Save

File menu, a photo's menu · Linux, with the trash

File or the editor, Save puts a JPEG or PNG photo with its edits in place of the original, in the same format, a JPEG at quality 92. The original goes to the desktop's trash first, where it can be restored, and the new file takes its name in one step. The camera data, author, copyright, place, an RGB colour profile and the file's own XMP stay (not XMP describing a motion photo, an HDR gain map or Camera Raw settings, which the save drops), and the tags kept beside it stay with the name; IPTC data, JPEG comments, PNG text and the camera maker's own notes do not. It is there once the photo has an edit, and it refuses, saying why, an animated or 16-bit PNG, a JPEG made partly see-through, a link, a read-only file, or a file changed on disk since it was opened. It asks first, unless Do not ask again was ticked; Settings, Saving over the original makes it ask again. Save a copy… keeps the original as it is.

### Save a copy…

File menu, a photo's menu · keys `Ctrl+S` · Linux, with the file chooser

File, Save a copy… writes the photo with its edits as a new file in JPEG, PNG, WebP, TIFF, GIF or BMP, with the format's quality, a pixel size and the colour profile kept or not. To make it smaller, choose a size in KB or MB or a percentage smaller: JPEG finds the best quality under the limit; the lossless formats compress harder, then shrink the pixel size until the file fits. A JPEG or PNG copy of a JPEG or PNG photo keeps the date taken, camera, lens and exposure when ticked, the author and copyright and the GPS place each only when ticked, and with Tags the tags and caption kept beside the photo, as XMP; orientation, previews, comments, maker notes and serial numbers are never copied. The original is never changed, and no file is replaced; the copy may be read by whoever may read the original.

### Print…

File menu, a photo's menu · keys `Ctrl+P`

File or a photo's menu, Print… (Ctrl+P) prints the photo, with the edits made in the editor, through the desktop's own print dialog, where the printer, copies, paper and orientation are chosen; the photo fills the page inside its margins, its shape kept. Where that dialog is not there or does not open, Medley asks the same in a dialog of its own and prints through CUPS. Medley writes no file for it.

### Send to

File menu, a photo's menu · Linux, with the programs and places found

File or a photo's menu, Send to hands the selected photos, else the current one, to a program or place found on this computer: e-mail, Telegram, a Bluetooth device, a phone through KDE Connect or GSConnect, a Dropbox or Google Drive folder, or a removable drive. Another folder… copies them anywhere. Medley itself sends nothing over the network and replaces no file.

Also shown as: Another folder…

### Open with

File menu, a photo's menu · Linux, with the programs the desktop offers

File or a photo's menu, Open with lists the programs this computer offers for the photo's type, its default program first, and opens the photo in the one you choose.

### Open containing folder

File menu, a photo's menu · Linux, with the file manager

File, Open containing folder shows the photo's folder in the file manager, with the photo selected where the file manager can.

### Move files to folder…

File menu, a photo's menu · Linux, with the file chooser

Move files to folder moves the selected photos on the disk into a folder you choose, after a list of every move. A name taken in the folder is never replaced, and albums that list the photos follow them.

### Import from scanner…

File menu · Linux, with the file chooser

File, Import from scanner… scans pages through SANE, on Linux, where a scanner is set up. Look for scanners asks SANE, whose network parts may also look on the local network; then choose the scanner, 150, 300 or 600 dots per inch, colour, grey or black and white, and JPEG or PNG, and Scan. The first scan asks for the folder; each page becomes a new file there, named as File names says, where {date} becomes the date in UTC and {n} a number after those already there (scan-{date}-{n} unless you type another), and Scan next adds the next page; a strip shows each page scanned, the newest first, and Add to album puts the pages into a photo album as they come. Every page in the feeder scans the whole stack at once, both sides of each page when Both sides is ticked and the feeder can. Stop ends a scan under way; Done opens the folder with the pages. The row shows only where SANE's scanimage is installed.

### Import from hospital disc…

File menu · Linux, with the file chooser

File, Import from hospital disc… copies the scans of a CD, a DVD or a stick that a hospital gives, or of any folder. Medley finds a disc by the list at its top, DICOMDIR, and Choose a folder… takes any other place, whose files then say themselves what they are. The window lists the studies, each with its patient, its day and what it is of; tick those to copy. Copy into a folder… asks for the folder, makes one in it for each study, and in that one for each series, and names the files 0001.dcm and on in their order, as the disc's own names say nothing. The first series then opens. The disc is only read, and no folder that was there is written into.

### Properties…

File menu, Image menu, a photo's menu · keys `Alt+Enter`, `I`

File, Image or a file's menu, Properties (Alt+Enter or I) shows every fact of the file, a kind of them under each tab, to look at and not to change. File: name, folder, size, dates, permissions, owner and SHA-256, which follows a moment after the rest; for a video, track or book what it says of itself too. Image: the pixel size, aspect, the resolution it records with the print size it means and the largest good print at 300 DPI, format, coding (baseline or progressive, subsampling) and colour profile, the camera and exposure, the place, the author, copyright, software and comments. EXIF, XMP and Other: every value the file keeps of each (EXIF also of TIFF and most camera raw files). DICOM: every element of a scan by its name and number, those of its sequences set in. Structure: the parts of the file. Find lists the facts of the open tab that hold what is typed, and a click on a value copies it.

### Exit

File menu · keys `Ctrl+Q`

File, Exit closes Medley; unsaved edits ask first.

## Edit

### Undo

Edit menu · keys `Ctrl+Z`

Edit, Undo and Redo take back the last step of the editor or do it again; Reset edits drops every step of the photo. Edits change only what you save as a copy.

Also shown as: Redo; Reset edits.

### Copy image

Edit menu, a photo's menu · keys `Ctrl+C`

Edit or a photo's menu, Copy image (Ctrl+C) puts the photo itself on the clipboard, with the edits made in the editor, so that other programs can paste it; Copy file puts the file there instead, to paste it in a folder. For a video, a track, a book or several files chosen, Ctrl+C copies the files, and the row reads Copy video, Copy track, Copy book or Copy files. Copy file path (Ctrl+Shift+C) copies the path as text.

Also shown as: Copy file.

### Copy file path

Edit menu, a photo's menu · keys `Ctrl+Shift+C`

Edit, Copy file path puts the photo's full path on the clipboard.

### Select all

Edit menu · keys `Ctrl+A`

Edit, Select all, Select none and Invert selection mark photos for the commands that act on several at once; Ctrl+click adds or takes out one photo, Shift+click a run.

Also shown as: Select none; Invert selection.

### Find

Edit menu · keys `Ctrl+F`

Edit, Find moves the keyboard to the search field above the photos, showing it if it was hidden; the search matches names and tags.

### Rename… (Edit menu)

Edit menu, a photo's menu · keys `F2`

Edit, Rename… gives the photo a new name; with several photos selected it renames them by a pattern. A name another file has is refused, never replaced.

### Move to trash…

Edit menu, a photo's menu · keys `Del` · Linux, with the trash

Edit or a photo's menu, Move to trash… (Del) moves the selected files, or the one shown, to the system trash with their sidecars, where they can be restored; albums keep their links. It asks first, unless Do not ask again was ticked; Settings, Deleting makes it ask again.

### Edit tags…

Edit menu, Tags submenu · keys `Ctrl+T`

Edit, Edit tags… gives the photo words to find it by and a caption, or adds the words to every selected photo; Remove tags in a photo's menu takes them off. Search and Library, Go to, Tags find photos by them. They are kept beside each photo in a sidecar file, photo.jpg.xmp, which digiKam and darktable read as well, and read back when the folder opens; the photo itself never changes. Tags added to many photos join the ones each has. A sidecar another program wrote or added to is read but left as it is. Renaming, moving or trashing a photo in Medley takes its sidecar along; Save a copy puts the tags and caption into the copy's XMP when Tags is ticked.

Also shown as: Tags; Remove tags.

### Edit metadata…

Edit menu, a photo's menu · Linux, with the file chooser

Edit or a photo's menu, Edit metadata… changes a JPEG's or PNG's description, author, copyright, date taken, keywords and place (latitude and longitude): Save writes them into the photo itself, the file as it was going to the trash, and Save as… into a new file where you choose, in the camera data and in XMP as the Metadata Working Group pairs them, the image data byte for byte. The photo's own XMP is updated and keeps every other property and language; the Camera data (EXIF) tab edits the camera data on its own: those fields, then every camera data value the file keeps (camera, lens, exposure, GPS and the rest) in every directory, each in its own type (numbers, fractions such as 28/10, text, or bytes in hexadecimal); the XMP tab does the same for XMP, every property with a value; Other holds what is neither, the JPEG comment and PNG text. Each value that can be written back whole can be changed (not the maker's notes or the thumbnail's), and the fields and values changed are saved together. An emptied camera data tag, comment or PNG text is taken out; an emptied XMP value stays, empty. A value that does not read for its tag keeps the dialog open and says why. IPTC data is kept as it is. Save beside the photo keeps the fields in its sidecar, photo.jpg.xmp, the keywords as its tags, when Medley wrote that sidecar or there is none. The camera maker's own notes are left out of what is saved.

## View

### Photos as

View menu

View, Photos as shows the photos as a grid of thumbnails, a list, a table, a large preview with a filmstrip, or large tiles (Ctrl+1 to Ctrl+5). In the list a video chosen alone plays in its thumbnail after a second, without sound; choosing another file, or several, stops it. In Preview a video plays in Medley, with its sound, through FFmpeg where it is installed: Play (or Space) starts it, Pause holds it, the arrows beside them (or on the keyboard) go back or on ten seconds, a click on the bar goes to that place, the speed button steps through 1×, 1.5×, 2× and 0.5×, the speaker mutes and the bar beside it sets how loud, the camera holds the video and shows its frame, whole, as a picture to save where you choose, as PNG or JPEG, and Stop ends the video; it stops when another photo is chosen, the view changes or StegoCode opens. Find photos with this face on a video looks for the face in the frame where it stands.

Also shown as: Grid; List; Table; Preview; Large.

### Zoom

View menu

View, Zoom fits the large photo to the window (F), shows it at its actual size (1), or zooms in and out in steps (Ctrl+= and Ctrl+−).

Also shown as: Fit to window; Actual size; Zoom in; Zoom out.

### Sort by

View menu

View, Sort by orders the photos by one property, from the lowest value or from the highest (Ascending, Descending); a click on the sorted column of the table turns the direction round. If equal, by orders photos that are equal in the first property by a second one, again in either direction; photos still equal follow their names.

Also shown as: Name; Date taken; Date modified; File size; File type; Path; Kind; Resolution; Orientation; Aspect ratio; Patient; Study and series; Scan type; Body part; Ascending; Descending; If equal, by; Nothing.

### Group by

View menu

View, Group by puts the photos under headings: by the year, month or day they were taken (else the day the file last changed), or the file last changed; by folder, format, kind (photos, books, music, video) or the name's first letter; by file size, pixel size, orientation or aspect ratio, in bands. Photos without a date, or whose size is not known yet, come last. Sorting by a date from the newest puts the newest years, months and days first. A click on a heading folds its photos away under it, and another unfolds them; Collapse all and Expand all do it for every group. Folded groups stay folded while the folder is open; as a filter does, a folded group leaves its photos out of the list, the count and the marks.

Also shown as: None; Date taken; Date modified; Year; Month; Day; Path; Year modified; Month modified; Day modified; File size; File type; Resolution; Orientation; Aspect ratio; Name; Kind; Patient; Study; Series; Scan type; Body part; Collapse all; Expand all.

### Sort albums by

View menu

Albums sort by name, by the date they were made, by the folder that holds most of their photos or by category, from the Albums list or View, Sort albums by.

Also shown as: Name; Date made; Folder; Category.

### Include subfolders

View menu

View, Include subfolders lists the files of every subfolder with the folder's own, apart from hidden folders, links, other drives mounted below and the system's own folders, at most 16 folders deep, 10,000 folders and 100,000 files; Group by, Folder puts them under their subfolder. Settings keeps the choice, under Folders.

### Full screen

View menu, a photo's menu · keys `F11`

View, Full screen (F11) shows the photo alone on the whole screen; Esc leaves it. There and in Preview a photo shows at the quality it needs: the one before stays, dimmed, until the next is ready, never a blurred thumbnail first, and the photo after it in the direction of travel is read ahead, so it shows at once.

### Slideshow

View menu · keys `F5`

View, Slideshow (F5) shows the photos one after another on the whole screen, with Previous, Pause and Next; Space pauses, the arrows move, Esc ends it. Settings sets the seconds between photos, the order (the list's from the photo shown, or random), each photo once a round, whether a round starts again or stops at its end, and whether the bar names the file; Play after the end starts a new round.

### Compare

View menu, a photo's menu

View or a photo's menu, Compare shows the selected photos, up to four. With one the other side is empty: a click in the strip of the folder below, or Choose from another folder…, picks what it is compared with; Add photo… brings the strip back for a third and a fourth, and × takes a photo out. They stand side by side, one above the other or, for the first two, under a slider or as their difference. The wheel zooms and dragging moves every photo together, so the same part of each shows, or each photo on its own with Zoom together off; a double click fits them again, or with Zoom together off the photo clicked. Two photos side by side or one above the other share the room at a line that drags, and Gap sets the space between photos, down to none. Save view… makes a picture of what shows, on white, at the detail of the photo shown smallest, never below the screen's, within 40 megapixels. Difference shows where the second photo differs from the first, brightened, and how much of it changed; a smaller or recompressed copy is scaled to the first photo's size, and a photo of another shape is stretched to it, which the line below says. Align lays the other photos over the first, turned, sized and moved so that what they show meets, whatever the light: two photos of one place, or two scans of one body. Where Medley finds no way, By 3 points asks for the same three spots in both, clicked in the same order; a click on a spot takes it away. Save aligned… then makes a picture of the second photo as it lies, of the first one's size, and Undo align goes back; a picture made shows first, and Save as… writes it where you choose, as PNG or JPEG; the files stay as they are. Compare works on previews up to 2560 pixels a side. Keys 1 to 4 choose the layout, + and − zoom, 0 fits, ← and → move the slider, Esc goes back.

### Previous frame

View menu · keys `PgUp`

View, Previous frame (Page Up) and Next frame (Page Down) step through a picture of many: a TIFF's pages, the frames of an animated GIF, PNG or WebP, a DICOM file's frames, each shown whole as the animation draws it by then, and the slices of a medical volume, NIfTI, NRRD or MetaImage, from its middle one; the photo shows which one, of how many, with a step back and on. Save a copy… keeps the frame shown; Save over refuses such a file, which would keep only one.

Also shown as: Next frame.

### Play frames

View menu

View, Play frames (Space, or the button over the photo) plays an animated GIF, PNG or WebP at its own pace, and the frames of a DICOM file or the slices of a medical volume round and round; again it stops at the frame that shows. The wheel over a fitted photo of many frames steps through them. An animation moves as soon as it shows large, unless Settings, Animated GIF, PNG and WebP says to wait for Play. A frame with edits that are not saved stays until they are saved or undone.

### Scan contrast

View menu

View, Scan contrast (and Contrast over the photo) sets which values of a grey scan show as black and which as white: a DICOM file's, NIfTI, NRRD or MetaImage. As the file says uses the file's own window, or, where it names none, the values it holds; Whole range goes from the lowest value of the frame to the highest. A CT, whose values are Hounsfield units, also has the usual windows by centre and width: Bone 400 / 1800, Lung -600 / 1500, Brain 40 / 80 and Soft tissue 50 / 400; the one chosen stays for every CT looked at next. Turn by dragging sets the contrast by hand for the scans of one series: down is brighter, to the right softer, and a double click goes back to the file's. The file and its values stay as they are; Save a copy… keeps the picture as it shows. Medley is a viewer, not a medical device: do not use it for diagnosis.

Also shown as: As the file says; Whole range; Bone; Lung; Brain; Soft tissue; Turn by dragging.

### Three planes

View menu

View, Three planes (and the cube over the photo) cuts a scan of many slices from below, from the front and from the side: a NIfTI, NRRD or MetaImage volume, a DICOM file whose frames lie in the body, or the files of a DICOM series in the folder of the one chosen, put in order by the places they name. The planes meet at one place: click or drag in a view to move it, and turn the wheel, or press the arrow up or down or Page Up or Page Down, to go through the slices of a view. One slice shows a single one; Brightest (MIP), Darkest and Average bring together what lies within the thickness set beside them. Seen through looks at the whole scan the same way from any side: drag it, or press Space to turn it round and round. The letters are the patient's sides: R and L right and left, A and P front and back, S and I head and feet; they show only where the file says them. The value where the planes meet stands above, and Scan contrast works as over the photo. A double click, or 1 to 4, shows one view alone, X hides the lines, and Esc goes back. Save this picture… and Save all… show the picture made, to be saved where you choose. A volume that needs more than 512 MB is shown smaller across its slices. Of several slices at one place, as in a series in time, those that belong with the one chosen show. What is odd about a scan, such as slices missing or at uneven steps, is said below. Medley is a viewer, not a medical device: do not use it for diagnosis.

### Grid

View menu

View, Grid shows lines over the photo every so many of its own pixels, in the preview, full screen and the editor, as a guide for straight lines and even spacing. Show grid (Ctrl+') turns it on and off; 8 to 128 px or Custom… set the spacing, and Smaller grid (Ctrl+[) and Larger grid (Ctrl+]), or Alt and the mouse wheel over the photo in the preview and full screen, halve and double it; there Ctrl and the wheel, or two fingers pinched on a touchpad on Wayland, zoom the photo. Each line is dark and light side by side, so it shows on any photo. The grid is remembered.

Also shown as: Show grid; 8 px; 16 px; 32 px; 64 px; 128 px; Custom…; Smaller grid; Larger grid.

### Split view

View menu

View, Split view ▸ Side by side or Top and bottom puts a second gallery beside or below the photos; the ticked row closes it. The second gallery shows one folder of its own, chosen with Folder…, with its own order, tile size and selection, and its keys act on it alone; the first time it opens in the folder the main side shows. When the two sides show different folders, its Copy and Move buttons, with an arrow to the main side, hand its selected photos to the main side's folder, and Copy to other side and Move to other side hand the main side's photos to it. A copy never replaces a file and a move shows its plan first. Swap trades the two folders, and a double click or Enter opens a photo in a window of its own.

Also shown as: Side by side; Top and bottom; Copy to other side; Move to other side.

### Toolbars and panels

View menu

View, Toolbars and panels shows or hides each bar and panel with its key. Show all shows every one; Reset to default shows every one but the filter bar, as Medley starts.

Also shown as: Show all; Reset to default.

### Folders panel

Toolbars and panels submenu · keys `F9`

View, Toolbars and panels: Folders panel (F9), Details panel (Ctrl+I) and Menu bar (Ctrl+M) show or hide the folder tree on the left, the photo's details on the right and the menu bar. The border between the left panels and the photos drags, and the width is kept.

Also shown as: Details panel; Menu bar.

### Collections panel

Toolbars and panels submenu · keys `F8`

View, Toolbars and panels: Collections panel (F8) shows or hides Favorites, the collections and the albums on the left.

### Search bar

Toolbars and panels submenu

View, Toolbars and panels: Search bar, Toolbar, Filmstrip and Status bar show or hide the search field with its Sort and Group choices, the view buttons below the photos, the thumbnails below the large photo and the status line at the bottom. Medley remembers them.

Also shown as: Toolbar; Filmstrip; Status bar.

### Shelves panel

Toolbars and panels submenu

View, Toolbars and panels: Shelves panel shows or hides the shelves at the bottom of the sidebar: Photos, Video, Music and Books, each with how many files its albums hold (Photos counts the favorites too). A click on a shelf shows its collections, and a new collection goes onto the shelf shown; an album of music opens in Music and one of books in Books.

### Filter bar

Toolbars and panels submenu · keys `Ctrl+Shift+F`

View, Toolbars and panels: Filter bar (Ctrl+Shift+F) shows a bar below the search field. It narrows the photos to a tag, a format, a shape (landscape, portrait or square), a range of dates and a range of file sizes in MiB, all at once and together with the search text. Dates read 2024, 2024-05 or 2024-05-31 and count the date taken, else the date the file last changed.

### Customize toolbar…

Toolbars and panels submenu

View, Toolbars and panels, Customize toolbar… chooses the toolbar's buttons and their order: the views, a space that pushes what follows to the right, the zoom buttons, Slideshow, and on request Rotate left and right, Edit, Copy image, Print… and Properties. The toolbar follows at once and keeps the choice; Reset to default brings back the first one.

### Clear filters

View menu

View, Clear filters empties the search field and every filter of the filter bar. An album, a tag or date chosen and a duplicate search stay as they are.

### Theme

View menu

View, Theme chooses the colours: Graphite, Light, Night or Ocean, a deep blue. Medley remembers it.

Also shown as: Graphite; Light; Night; Ocean.

## Library

### Photos

Go to submenu · keys `Alt+1`

Library, Go to lists the albums, the collections, the tags or the dates of the listed photos in place of the photos (Alt+1 to Alt+5); Esc goes back to them. The dates form a tree of years, months and days that opens as far as you like. A click on a row shows its photos.

Also shown as: Go to; Albums; Collections; Tags; Dates.

### Map

Go to submenu · keys `Alt+6`

Library, Go to, Map (Alt+6) shows where the listed photos were taken, from their GPS positions, as numbered marks; marks close together join, and a click on one shows its photos; it follows the search and filters. Drag to move, the wheel or the + and − buttons to zoom, and ⤢ fits every photo. The map is a plain grid until you allow its streets and coast lines from OpenStreetMap's servers, in the map or in Settings; those servers then learn which part of the world is shown, and the squares are kept a week in ~/.cache/medley/map-tiles.

### People

Go to submenu · keys `Alt+7`

Library, Go to, People (Alt+7) finds the faces in the listed photos on this computer and groups them into people, the person with the most photos first; a click on a person shows their photos. The first time, Tools, Face models… fetches the two model files it needs. What Medley learns of each face stays in ~/.local/share/medley/faces.txt for this account alone, so a photo is read once while it stays the same; Forget faces in Tools, Face models… deletes it. Above a person's photos, or the photos Find photos with this face shows, Name… gives the person a first and last name, a comment and tags, on the photos marked or every one shown; the name stays in people.txt beside the albums, never in the photos, so People lists the person by name, recognizes them in other photos, and the search box finds their photos by it. A name someone has already joins the two; Rename… changes it, Take out takes the photos marked, or the one selected, out of the person, to show apart and be named as someone else, and Forget name, clicked twice, forgets it.

### Music

Go to submenu · keys `Alt+8`

Library, Go to, Music (Alt+8) lists the music of the open folder, or of another folder or an M3U playlist, with its title, artist, album and year, in the order Sort chooses. A double click plays a track and the player goes on to the next; it pauses, seeks and sets the volume, and shows the cover. Medley plays MP3, AAC and ALAC (M4A), FLAC, Ogg Vorbis, WAV and AIFF itself and, on Linux, hands the sound to PipeWire or ALSA; a track that cannot play is passed over. Edit tags… saves a copy of the track with new tags; Save playlist… writes a new M3U file. Nothing sounds while StegoCode is open.

### Books

Go to submenu · keys `Alt+9`

Library, Go to, Books (Alt+9) lists the PDF, DjVu, comic (CBZ, CBR) and EPUB books of the open folder, or of another folder, and reads one: a double click opens it where reading stopped. The arrow keys and Page Up and Down turn the pages; Bookmark marks the page, and a note can be added to it. Places, bookmarks and notes stay in books.txt beside the albums (by default ~/.local/share/medley) for this account, never in the book, and Export notes… writes them to a new text file. In an EPUB or FB2 the text can be chosen with the mouse; a right click opens the reader's menu: Reading (Chapter, a chapter that scrolls; Pages, screens that fit the reader with no scrolling, turned by the arrow keys, Page Up and Down, Space, the wheel or a click on a side; or Continuous, the book as one scroll, the chapters before and after read in as the one read changes; kept for each book), Copy, Copy as quote (with the author, title and page), Search in the book, Search the web, Look up in Wiktionary and Translate in the browser (in a build that may go online, in the browser, only on a click; the person's language is the one looked up in and translated into), Translate… (the text chosen or the page, in Translate… on this computer, from the book's language), Highlight in yellow, green, blue or pink, Add note… on the text chosen (both kept with the bookmarks, listed beside the page, where a click chooses the text again, and written by Export notes…), Read aloud from there (through Speech Dispatcher, where installed, in the book's language; Voice… chooses among the voices of its synthesizers, RHVoice's sounding most natural, and the speed, kept in Settings), Bookmark or remove the bookmark, Select the page, Go to page…, Contents… (as the book names its chapters), Find… (Ctrl+F, forward and back through the pages), the text's size and a theme (Medley, light, sepia or dark), and Full screen. Sign page… opens your signatures (Image, Signature…) to choose one, or the pad to draw one, and lays it on the page of a PDF shown as a pen writes it: drag it where it belongs and any corner to make it larger or smaller; Signatures…, or Edit… in its right-click menu, changes it or puts another in its place, Remove (also in that menu) or Delete takes it away; then Sign makes the signed PDF, the signature added at the end so every byte of the book stays, and it opens in the reader to look at, not saved yet: Save puts it in the place of the book (which goes to the trash), Save as… where you choose, Discard drops it. A digital signature made before shows the document as changed since; an encrypted, damaged or certified PDF is refused. On Linux, PDF pages are drawn by Poppler, DjVu by DjVuLibre and CBR archives read by unrar, where installed.

### New album…

Library menu, Add to album submenu

New album makes an album, from the selected photos when you start it from them. Albums carry categories, which work like tags for albums. A collection holds albums, and Rename… (with the categories) or Rename collection change them later.

Also shown as: Rename…; New collection…; Rename collection…

### Albums by patient

Library menu

Library, Albums by patient, shown while a DICOM file is chosen, puts the listed scans, or the marked ones, into an album for each patient they name, all in the collection Patients. Done again with more files it adds what is new. The files stay where they are.

### Rename album

Library menu

Library manages the albums and collections of the shelf shown (Photos, Video, Music or Books; on Music the albums are called playlists): New makes one, and Rename, Move to a collection, Merge into and Delete each open the list of them to choose the one to change. The same commands are in the menu of a right click on an album or a collection, and under Album… and Collection… above one shown.

Also shown as: Move album to a collection; Merge album into; Delete album; Rename collection; Merge collection into; Delete collection.

### Find missing photos…

Library menu · Linux, with the file chooser

Library, Find missing photos… looks in a folder you choose, and in the folders below it, for the album's photos that were moved outside Medley, by their name and size.

### Arrange files by collections…

Library menu · Linux, with the file chooser

Library, Arrange files by collections… moves the photos albums list into folders that follow them under a folder you choose, a folder for each collection with one for each of its albums and its own photos beside them, and Albums without a collection for the rest; Favorites are left where they are. A list of every move comes first. A photo in several albums goes with the first and the others follow it; a name taken there is never replaced.

## Image

### Edit photo…

Image menu, a photo's menu · keys `Ctrl+E`

Image, Edit photo… opens the editor: crop, turns and flips, resize, colours, filters, effects, red eye and metadata cleaning, each step undoable. It shows the photo before editing beside the result, or one above the other where that shows both larger, or as Side or Stacked chooses; the line between them drags either way to give one more room. Before and after switches to the result alone, where Show original compares, and holding \ shows the photo before editing over the result until it is let go, the tool in use left as it is. Ctrl and the mouse wheel zoom at the pointer, and the buttons at the lower right zoom out, back to the whole photo and in; a large photo zooms as far as the reduced copy the editor works on shows sharply, a smaller one up to 16 times. Zoomed, the wheel, the middle button or a drag where no tool draws moves the photo, and the photo before editing follows; a double click where no tool draws fits it again. The original changes only on Save, which moves it to the trash first; Save a copy writes the result at full size.

### Rotate left

Rotate and flip submenu · keys `Ctrl+L`

Image or a photo's menu, Rotate and flip turns the photo left, right or by 180° or mirrors it (Ctrl+L, Ctrl+R) in the editor; the photo changes only through Save. On a video, or several marked ones, Rotate shows them turned at once, in the list and as they play, and from then on, also after they are renamed or moved. Save then puts the turn into the files without encoding them again, so nothing is lost: an MP4 or MOV changes only in the lines that say how it is turned, and turning it back undoes it; an MKV or WebM is written again, the file as it was going to the trash. Save as… writes turned copies; a kind that cannot keep a turn, such as AVI or MPEG, becomes an MKV with the same picture and sound. MKV, WebM and those copies need FFmpeg 6.1 or later, and some older players show them unturned.

Also shown as: Rotate right; Rotate 180°; Flip horizontal; Flip vertical; Rotate and flip.

### Auto by content

Rotate and flip submenu

Image, Rotate, Auto by content turns the photo so the faces in it stand upright, judged on this computer by the face models (Tools, Face models…); a photo without a face stays as it is. Save to keep the turn.

### Crop…

Image menu · keys `Ctrl+Shift+X`

Image, Crop… opens the editor's crop: drag a box on the photo or type it in pixels, free or at 1:1, 4:3, 3:2 or 16:9, upright or across.

### Resize…

Image menu · keys `Ctrl+Shift+R`

Image, Resize… opens the editor's resize, by pixels or by a percentage.

### Adjust

Image menu

Image, Adjust opens the editor's colours with a live preview: exposure in stops, which keeps colours in proportion and rolls bright parts off instead of clipping them; brightness and contrast; highlights and shadows, which recover a bright sky or open dark faces; temperature and tint for the white balance; vibrance, which lifts dull colours more than vivid ones; saturation, gamma and sharpening. Apply makes them one step. Auto level and the filters Black and white, Sepia, Warm, Cool and Negative are there too.

Also shown as: Brightness and contrast…; Exposure…; Highlights and shadows…; White balance…; Vibrance…; Saturation…; Gamma…; Sharpen…; Auto level; Black and white; Sepia; Warm; Cool; Negative.

### Levels and curves…

Adjust submenu

Image, Adjust, Levels and curves… opens the editor's levels over the histogram of the photo: Input black and Input white set the values that become black and white, Middle tones brightens or darkens what lies between, and Output black and Output white narrow the result (the other way round, they invert it). Curves bends the tones through up to sixteen points: a click adds one, a drag moves it, a double click takes it out. Both work on red, green and blue together or on the one channel the switch names, live in the preview; Apply, in either view, makes both steps, after any colour sliders still open.

### Replace colour…

Adjust submenu

Image, Adjust, Replace colour… changes one colour of the photo and its near shades to another: click the photo to pick it, or type it as #RRGGBB or three numbers as Pixel info copies them, or click a colour's swatch for the colour panel, as in every colour field of Medley: Simple holds the usual colours, Palette the whole spectrum, a square of colourfulness and brightness beside a strip of hues. Tolerance sets how far a shade may differ, from nearly that colour alone at 0. Keep shading moves each pixel's hue and keeps its light and dark; Flat colour paints the new colour. Show what changes marks the pixels in pink; Apply makes it a step.

### Effects…

Image menu

Image, Effects… opens the editor's effects with a preview of each on the photo: Warmer, Cooler, Darker edges, Blurred edges, Vintage, Lomo, Infrared, Film grain, Fade, Duotone, Pencil sketch, Pixelate, Tilt-shift, Halftone, Coloured edges, Oil paint, Watercolour, Colour pencil and Raindrops. Click one to see it on the photo, set its strength below and apply it; Oil paint, Watercolour and Colour pencil also take a Size for the brush or stroke, and Raindrops an Amount and a Size for the drops. Each is one step that Undo takes back. Effects work on photos of up to 50 megapixels.

### Remove red eye…

Image menu

Image, Remove red eye… opens the editor's red-eye tool: drag a box over an eye to take the red out of it.

### Select

Image menu

Image, Select opens the editor's Select tool with a box, an ellipse, a freehand lasso or a polygon: drag on the photo (Shift for a square or a circle), or for a polygon click each corner and click the first again or double-click. Soft edge fades the outline's edge by up to a tenth of the photo's shorter side, and Choose the outside turns the selection round. Cut out keeps only the selection and makes the rest transparent, trimmed to it unless you untick Trim; Fill selection lays a colour over it; Copy selection puts the part on the clipboard with a transparent background. Blur and Squares make the selection unreadable, as a face or a number plate, as much as Hide says; the blur takes in nothing from beside it. Cut out, Fill, Blur and Squares are steps that Undo takes back. Save a copy then suggests PNG, which keeps the transparency as WebP and TIFF do; a JPEG puts white there. Pixels that are cut away are cleared, not only hidden. On a photo of more than eight bits a channel, Fill, Blur and Squares write their pixels at eight bits.

Also shown as: Rectangle; Ellipse; Freehand lasso; Polygon.

### Remove background

Select submenu

Image, Select, Remove background finds what the photo shows and tells it apart from what is behind it, on this computer: the editor's Select tool opens, the rest is tinted red, and Cut out makes it transparent. Quick finds any subject in about a second, People finds people with their hair, and Best finds any subject finely, in about 20 seconds and with some 8 GB of memory; each is a model (U²-Net small, MODNet and BiRefNet lite) that the button fetches the first time, checks and keeps in ~/.local/share/medley/models. Nothing of the photo leaves the computer. To mend what was found, choose Add or Take away and draw a box, an ellipse, a lasso or a polygon on the photo; Undo the last change takes that back. Soft edge and Choose the outside work as with any selection, and so do Fill, Blur, Squares and Copy selection: with the outside chosen, Blur softens the background and leaves the subject sharp. The model sees the photo at the size the editor shows it, so the edge on a much larger photo is a few pixels soft.

### Cut out…

Select submenu

Image, Cut out… opens the editor's Select tool: outline the part to keep and click Cut out; the rest becomes transparent and the photo is trimmed to the part. Save it as PNG, WebP or TIFF; a JPEG has no transparency. The original stays as it is.

### Draw

Draw and text submenu

Image, Draw opens the editor's Draw tool: drag on the photo freehand with a pen (smooth and even), a brush (soft edge), a pencil (hard edge) or a marker (see-through), or draw a line, an arrow, a box or an ellipse, a box or an ellipse as an outline, filled, or both, so what is under it is covered; in a colour, width and opacity you choose. The eraser takes away the strokes it touches, the photo under them staying. Each stroke is a step that Undo takes back, in the panel too. What is drawn stays an object until the photo is turned, cropped or resized after it: Select chooses a stroke with a click, then a drag moves it, a corner resizes it, and Remove stroke takes it away, each a step of its own. Strokes join the photo's pixels only when it is saved.

Also shown as: Draw and text.

### Add text…

Draw and text submenu

Image, Add text… opens the editor's Text tool: one line or several, in any font of the system, bold, italic and underlined as you choose (bold and italic are made when a family has no such face), its lines aligned left, centred, right or justified; its size in the photo's pixels, its colour, opacity and a shadow. A click on the photo places the text there and a drag on its box moves it, or a corner, an edge or the middle holds it. It shows on the photo as you type; Apply text makes it a step that Undo takes back, in the panel too. On a photo of more than eight bits a channel, the pixels under the text are written at eight bits.

### Add watermark…

Draw and text submenu

Image, Add watermark… opens the Text tool set for a watermark: small, white at 40 % opacity in the bottom right corner, with © when no text was typed yet; change it and Apply text as with Add text.

### Add signature

Draw and text submenu

Image, Add signature opens your signatures to choose one, or the pad to draw one, and Add to photo lays it on the photo as one stroke of the Draw tool, written as a pen leaves it, at most a quarter of the photo wide and a sixth of it tall, in the bottom right corner, chosen at once: drag it where it belongs, drag a corner to make it larger or smaller, and Delete or Remove stroke takes it away, as any stroke. It is a step that Undo takes back.

### Signature…

Draw and text submenu

Image, Signature… shows your signatures, up to five, each drawn as a pen leaves it: rounded, thinner where the hand moved fast, tapering at both ends. Choose one to change it, draw on the pad, choose its ink (black, blue, dark blue, red, green or violet) and Keep changes, or Delete it; New draws another. Medley keeps them in your account's own settings folder, a file only you can read, and never sends them anywhere. Clear starts the pad again. Add signature lays one on a photo, and the books, on a page of a PDF with Sign page….

### Auto-crop borders…

Scans submenu

Image, Scans, Auto-crop borders… finds an even border around the photo, white, black or grey as a scanner's lid or a frame leaves it, with dust and noise allowed, and puts the editor's crop box inside it for a check; Apply crop cuts it, and Undo takes it back.

### Straighten…

Scans submenu

Image, Scans, Straighten… opens the editor's Rotate tool, where the Straighten slider turns the photo up to 45° either way in tenths of a degree, previewed as you move it, and keeps the largest area of the same shape inside, so no corner is empty; Apply straighten makes it a step that Undo takes back.

### Correct perspective…

Scans submenu

Image, Scans, Correct perspective… opens the editor's Perspective tool: drag each of the four corners onto a corner of a page or picture shot at a slant, and Apply perspective makes what is inside a straight rectangle, as long as its longer sides. Undo takes it back.

Also shown as: Scans.

### Split scanned photos…

Scans submenu · Linux, with the file chooser

Image, Scans, Split scanned photos… finds the photos laid on a scanner at once, as the areas that differ from the lid's even colour, and writes each, with the editor's edits, into a folder you choose as a new file named after the scan with -part-1 and on; marks under 6 % of the scan's width or height count as dust. The photos need space between them (photos laid edge to edge closer than 1.5 % of the scan count as one) and must leave the scan's corners free; a photo crossed by a band of the lid's colour may come out in pieces. The scan itself is not changed.

### Channels

Image menu

Image, Channels works on the photo's colour channels as editor steps, undone like any other. Swap colours puts red, green and blue in another order, such as RGB to BGR, which mends a photo whose red and blue were mixed up. Extract channel keeps one channel, red, green, blue or the transparency, as a grey image. Remove alpha channel… lays a photo with transparency on white, black or grey. Extract channel → Alpha and Remove alpha channel… are greyed out when the photo has no transparency.

Also shown as: Swap colours; RGB to RBG; RGB to BGR; RGB to BRG; RGB to GRB; RGB to GBR; Extract channel; Red; Green; Blue; Alpha; Remove alpha channel…

### Set DPI…

Image menu

Image, Set DPI… sets the resolution saved copies record, which sets their print size; the pixels stay as they are, and Undo takes it back. Without it, a copy keeps the resolution of its original, in JPEG and PNG.

### Set as desktop background

Image menu, a photo's menu · Linux, with a GNOME or KDE desktop

Image or a photo's menu, Set as desktop background shows the photo on the desktop of GNOME or KDE Plasma. Medley first copies it to the backgrounds folder of your account, so the background stays when you move or delete the photo.

## Tools

### Batch actions

Tools menu

Tools, Batch actions applies one action to the selected photos, else to every listed one: converting them or renaming them by a pattern, each after a preview. For one photo, Rename… in Edit or the photo's menu renames it alone.

### Convert… (Batch actions submenu)

Batch actions submenu · Linux, with the file chooser

Tools, Batch actions, Convert…, Resize…, Rotate…, Add watermark… and Combine steps… (Ctrl+B) open one page: the selected photos, else every listed one, go through the steps on its left in their order, and the photo shows before and after them. Convert… starts with another format, Resize…, Rotate… and Add watermark… with their step, and Combine steps… with the steps of the last time. Add step offers sizes, turns, an angle, flips, a shape with the photo cut or room added round it, a frame, even borders cut off, the background removed, light, levels, curves, filters, effects, sharpening, a colour replaced, a text or watermark, clear parts filled and the DPI. Untick a step to pass it by, and move it with the arrows. Skip it leaves a photo out, and Steps of its own gives it others than the rest. The last row, Files, sets the format, how small a file must be, the name, such as {date}_{n}, and what is kept of the metadata. Save to a folder… writes new files and never writes over one; Save puts JPEG and PNG photos in the place of their files, which go to the trash. The steps can be kept as a preset, in ~/.config/medley/batch-presets.txt.

Also shown as: Resize…; Rotate…; Add watermark…; Combine steps…

### Rename… (Batch actions submenu)

Batch actions submenu

Tools, Batch actions, Rename… renames the selected photos, else every listed one, by a pattern with {name}, {n}, {date} and {folder}, after a preview of every new name; no file is ever replaced.

### Rotate videos…

Batch actions submenu

Tools, Batch actions, Rotate videos… turns the selected videos, else every listed one, left, right or by 180°: at once where Medley shows them, and into the files too when that is ticked. An MP4 or MOV changes in place, which turning it back undoes; an MKV or WebM is written again, and the file as it was goes to the trash. Select the videos of one orientation by View, Group by, Orientation.

### Clean metadata… (Batch actions submenu)

Batch actions submenu · Linux, with the file chooser

Tools, Batch actions, Clean metadata… writes the selected photos, else every listed one, into a folder you choose without the groups of metadata you tick, as Clean metadata does for one photo: the image data byte for byte, JPEG and PNG only. The originals never change.

### Without patient data…

Batch actions submenu · Linux, with the file chooser

Tools, Batch actions, Without patient data… does the same for the DICOM files marked, else for every one listed: the same boxes over each, and one folder for the copies.

### Find exact duplicates

Duplicates submenu

Tools, Duplicates, Find exact duplicates shows the listed photos whose files are identical, in sets. Move extra copies to trash… then keeps the copy with the shortest name of each set and moves the others to the system trash, after a confirmation.

Also shown as: Move extra copies to trash…; Duplicates.

### Join images…

Tools menu, a photo's menu · Linux, with the file chooser

Tools or a photo's menu, Join images… lays two to 64 photos, the selected ones when two or more are, else every listed one, in the order they show, on one new image: in a row, each brought to the lowest photo's height; in a column, to the narrowest photo's width; or in a grid of cells the size of the smallest photo. A gap of up to 400 pixels goes round and between them, on a colour you type or, for PNG, clear. No photo is enlarged, and a sheet over 32 megapixels is made smaller as a whole. Open canvas shows them laid out so on a sheet: drag a photo to move it and its corner to resize it; put it to the back, down, up or to the front; turn it, flip it, make it see-through, crop each of its edges as it shows, or take it off the sheet (Delete). Change the sheet's size and colour, make it clear for a PNG, or fit the sheet to the photos; what lies off the sheet shows dimmed. Save puts the sheet together at full size and writes a new file where you choose; the photos stay as they are. Back or Esc leaves the canvas, and what was not saved goes.

### Create panorama…

Tools menu · Linux, with the file chooser

Tools, Create panorama… joins 2 to 24 photos taken one after another along a row, the selected ones, else every listed one, in the order they show from left to right, into one wide picture, which shows before it is saved: Save as… writes it where you choose, as JPEG or PNG, and Discard drops it. Each photo should overlap the next by a sixth or more, better a third. Medley finds how far each photo lies right of and above or below the one before, even when one shot is a little brighter, places each seam in the middle of the overlap and fades it over a narrow band, and keeps the strip all photos share, made smaller where needed to stay within 32 megapixels. It only shifts the photos: shots turned or tilted between them, or taken close up with a wide lens, may not line up, and the message names the pairs that matched poorly.

### Recognize text…

Tools menu

Tools, Recognize text… reads the text of the selected photo on this computer, in English, German, French, Italian, Spanish, Chinese and Russian, with PaddleOCR's models (Apache-2.0), which it fetches on a click the first time and checks before keeping them in ~/.local/share/medley/models. Nothing of the photo leaves the computer. Copy all puts the text on the clipboard, and Save as text… writes it to a new file. Where this Medley translates, Translate… hands the text to Translate, and On the photo… hands it line by line: once translated there, Lay on the photo opens the photo in the editor with each line's translation written over the line, in its place and height: Undo takes it back, Save puts it in the photo and Save a copy… in a new file where you choose. For a PDF the row reads Make searchable PDF…: each page that shows no text yet is drawn at about 300 dots an inch and read, and a copy is made with the lines laid on the pages as text that is not drawn, so the pages look as before while a reader finds, chooses and copies the text; every byte of the book stays. The copy opens in the reader to look at, not saved yet: Save puts it in the place of the PDF (which goes to the trash), Save as… where you choose, Discard drops it. An encrypted, damaged or certified PDF is refused.

### Translate…

Tools menu

Tools, Translate… translates text on this computer between English, German, French, Italian, Spanish, Russian and Chinese with Firefox's translation models (MPL-2.0); two languages other than English go through English. The first time, Download fetches a direction's model, 37 to 70 MB, from Mozilla's servers (two for a pair through English) and checks it before keeping it in ~/.local/share/medley/models/translate; those servers serve Firefox and may move. Translate keeps the text on the computer. Where Medley may go online, Translate online sends it instead, on a click, to the service chosen in Tools → Settings…, whose terms show there first: DeepL, Google Cloud Translation or Microsoft Translator with your own key, kept in the system keyring through secret-tool, or a LibreTranslate server at the address you give. Recognize text's Translate… hands its text over.

### Assistant…

Tools menu

Tools, Assistant… is a conversation with Claude, by Anthropic, with your own key from the Anthropic Console, which Tools → Settings… keeps in the system keyring (Medley holds no key of its own) beside the model asked, claude-opus-5-5 unless you name another. A message goes online only on Send, with the conversation so far and the paths of the folder shown and the file chosen; Claude may read through Medley's tools the files of a folder (names, dates, sizes, places, tags), a file's facts and the albums, and what they read goes to Anthropic too; photos themselves are never sent. It may propose adding files to an album, which waits for your Allow. Stop ends a message under way, as StegoCode opening does; New conversation starts afresh.

### Clean metadata… (Tools menu)

Tools menu, a photo's menu · Linux, with the file chooser

Tools, Clean metadata… lists what the photo carries besides its pixels, by group: the place, the camera, the dates, the author, captions, previews and more. Save takes the groups you tick out of the file itself, the file as it was going to the trash, and Save as… writes a new one where you choose; the image data stays byte for byte, so the quality does. It also saves a plain JPEG for StegoCode.

### Copy without patient data…

Tools menu, a photo's menu · Linux, with the file chooser

Tools, Copy without patient data… makes a copy of a DICOM file, or of the files marked, that does not say whose it is. The window lists what goes: the patient's name, number, birthday and address, the dates and times, the hospital, the doctors, the devices, remarks and everything a maker added in a way of its own; what the picture needs stays, as its size, depth, distances and contrast. What you type stands in the place of the name, and the numbers that tie a study's files together are changed alike in all the copies made at once, so that they still belong together. Names written in the picture itself are not found by themselves: drag over them to paint them black, and click a box to take it away; around an ultrasound's own picture, where names mostly are, boxes stand already. DICOM keeps the values of the pixels, which needs a file whose pictures are not compressed where a box is painted; PNG and JPEG keep the picture as it shows, and a file of more than one frame, or a series, also becomes a moving GIF or, where FFmpeg is installed, an MP4 film. Save as… then asks where the copy goes; several go into a folder, numbered, as their own names may tell the patient's. Look at a copy before you give it away: no program finds every name. The files themselves do not change.

### File structure…

Tools menu

Tools, File structure… lists the parts of the photo's file in order, such as the JPEG segments, with their offsets and sizes; the text copies with one click.

### Open in hex editor

Tools menu · Linux, with an installed hex editor

Tools, Open in hex editor shows the photo's file byte by byte in GHex, Okteta, Bless or wxHexEditor, whichever is installed; the row shows only when one is. The editor opens the photo itself; Medley writes nothing. There, Save replaces the photo with the changed bytes and Save As writes them to another file, which keeps the photo as it was. Open the folder again to see a saved change in Medley.

### Pixel info

Tools menu · keys `P`

Tools, Pixel info (P) turns the pointer into an eyedropper over the large photo and in full screen: it shows the colour under it as HEX, RGB and HSL with its position in the photo's pixels. A click copies the HEX code and keeps the colour in a row below, where a click copies it again; the last seven stay, and Save… writes them to a text file. On a photo larger than 40 megapixels the colour is read from the reduced preview.

### Measure and mark

Tools menu · keys `M`

Tools, Measure and mark (M) measures on the large photo and in full screen: a length, an angle, the angle between two lines (Cobb), an ellipse and an outline; an arrow shows something and a note says it. Drag a line or click its ends; Shift keeps it straight; drag a line or a round point to move it, and Delete removes the one chosen. Lengths and areas are in mm, cm or inches where the file says how large a pixel is, as DICOM scans, ultrasound and medical volumes do, and the line over the photo says where that scale comes from: a plain X-ray is measured at the detector, so what lay away from it is smaller than it reads. Any other photo is measured in pixels until Set scale… is told how long the chosen line is, such as a coin's 23 mm. An area gives its size and the average, spread, smallest and largest of its pixels, in Hounsfield units for a CT. The pencil writes beside any of them. They are kept on this computer, apart from the file, and come back with the picture even after it was renamed, moved or copied: it is known by what it holds. A button over the photo says that it has marks, and on which frames. Copy gives them as text, and Save as… draws them on a new picture. Medley is a viewer, not a medical device: do not use its measurements for diagnosis.

### StegoCode…

Tools menu

Tools, StegoCode… opens the StegoCode workspace, which hides text or files in JPEG photos and recovers them. Its key sequence is Ctrl+F5 unless Settings records another one. Closing it returns to the photos as they were.

### Face models…

Tools menu

Tools, Face models… shows the two files the face features use, YuNet (MIT) and SFace (Apache-2.0) from the OpenCV Zoo, and fetches them on a click, checking each file before it is kept in ~/.local/share/medley/models. Nothing about the faces leaves the computer.

### File associations…

Tools menu

Tools, File associations… shows which program opens each kind of file Medley opens, JPEG, PNG, WebP, TIFF, GIF, BMP, ICO, TGA, SVG, PSD, HEIF, AVIF, DICOM, fonts, camera raw files, books and music, for this account; SVG, PSD, DICOM, fonts, camera raw files, books and music start unticked, so the program that edits, reads, shows, develops or plays them keeps them unless you tick them. It shows once by itself at a first start. On Windows, which lets no program make itself the default, Make Medley the default adds Medley among the programs for the kinds ticked and opens Settings → Default apps on Medley's page, where you choose. On Linux, tick the types Medley should open and Make Medley the default: Medley writes its own entry among the account's programs, hidden from the menus and starting this copy of Medley, sets itself through the desktop, and keeps the programs it replaces. With nothing ticked it only writes its entry again, for a copy of Medley that moved. Put back earlier programs restores them for the types Medley still opens; a type that had no program before stays Medley's, and the entry stays for Open with. At start Medley puts its icon among the account's icons and, when it has no entry yet, writes one for this copy, so the dock shows Medley's icon; which program opens a type changes only when you click, and only for this account.

### Settings…

Tools menu · keys `Ctrl+,`

Tools, Settings… sets the theme, the slideshow (seconds, order, end and file name), whether a folder lists its subfolders' files, the shared thumbnail cache, whether File → Recent keeps its list, whether Move to trash and Save ask first, where Medley may go online the map's background and, where it translates, Translate online's service and key, and the key sequence that opens StegoCode.

## Help

### Manual

Help menu · keys `F1`

Help, Manual (F1) shows every command with where it is, its keys and what it does, menu by menu.

### Keyboard shortcuts

Help menu · keys `Ctrl+F1`

Help, Keyboard shortcuts (Ctrl+F1) lists the keys of Medley's commands.

### Support…

Help menu

Help, Support… tells how to report a problem: it shows the project's issue page and the facts a report needs (Medley's version, the system's name and the desktop), each with a button that copies it. Medley sends nothing.

### Report a bug…

Help menu

Help, Report a bug… opens the project's new-issue page in the browser, only on this click, with a short outline and the facts of Support… filled in: Medley's version, the system's name and the desktop, no path or name of yours. Nothing is sent until you submit the issue there.

### About Medley

Help menu

Help, About Medley shows the version and the licence, with a button that copies the project's address.

## A photo's menu

### Save frame as picture…

A photo's menu

A video's menu, Save frame as picture… shows the video's frame, where it plays or stands, whole, as a picture to look at: Save as… writes it where you choose, as PNG or JPEG, Discard drops it. The camera under a video in Preview does the same.

### Add to favorites

A photo's menu · keys `.`

The star (.) puts the selected photos into Favorites without a category; pressing it again takes them out of Favorites. All favorites in the Albums list shows every starred photo. The star lives only in Medley's lists, never in files or sidecars.

### Add to album

A photo's menu

Right-click one or several photos and choose Add to album, then a collection and an album in it, an album that stands alone, or New album. Or drag the chosen photos from the list onto an album or a collection in the side panel: the row under the pointer lights up, and letting go adds them. The photos stay where they are.

### Remove from album

A photo's menu

In an album, or in a collection's own photos, Remove from album takes the selected photos out of it. The files stay.

### Convert… (a photo's menu)

A photo's menu · Linux, with the file chooser

A photo's menu, Convert… saves it, or the selected photos, in another format beside the originals.

### Compress PDF…

A photo's menu

A PDF's menu, Compress PDF… makes a smaller copy, which opens in the reader to look at, not saved yet: Save puts it in the place of the PDF (which goes to the trash), Save as… where you choose, Discard drops it. Without loss packs what the PDF left unpacked, drops what no page uses and the earlier versions an edit left, and packs the objects together; nothing seen changes. Smaller pictures also writes each photo of the PDF, in colour or grey, again as JPEG, no longer than 2000, 1400 or 1000 pixels at quality 75, 60 or 50. No larger than a size in KB or MB, or a percentage smaller, tries those steps from the lightest and keeps the first that fits, else the smallest it made, and says so. Text, links, forms and pages stay as they are; a digital signature made before no longer holds in the copy, which Medley says; an encrypted, damaged or certified PDF is refused.

### Save pages as pictures…

A photo's menu

A PDF's menu, Save pages as pictures… saves its pages, all or those named such as 1-3, 5, 8-, as JPEG or PNG at 72, 150 or 300 dots an inch, drawn by Poppler, into a new folder named after it where you choose, page-001 and on; the PDF never changes.

### Make PDF from photos…

A photo's menu

A photo's menu, Make PDF from photos… puts the photo, or the photos marked, into one PDF, a page each in the order shown: on A4 or Letter with no, small or normal margins, turned to suit a wide photo when ticked, or on pages of each photo's own size. Each goes in upright as JPEG, up to 4000 pixels on its longer side; the PDF opens in the reader to look at, not saved yet: Save as… puts it where you choose, offering the first photo's folder and name with -photos, and Discard drops it.

### Find photos with this face

A photo's menu

A photo's or a video's menu, Find photos with this face shows the listed photos in which the largest face of the photo, or of the video's frame shown, appears, found on this computer by the face models; Show all photos returns to the whole list.

### Hide in StegoCode…

A photo's menu

A JPEG photo's menu, Hide in StegoCode… opens StegoCode with the photo, or the photos marked, already in its list of carriers, to hide text or files in them.

## Other commands

### Open album

An album's menu

A click on an album, or Open album in its menu, lists its photos wherever they are. Photos that are no longer where the album says show as missing. A collection of photos or videos holds photos of its own too, listed by its first row, Photos in it. Files dropped on the window from the file manager while an album, such a collection or Favorites is open go into it and show at once, kept with no Save: only links are kept and the files stay where they are; a dropped folder gives its own files, and only files of the shelf's kind go in.

### Collection

An album's menu

Collection in an album's menu moves the album into a collection, or out of every collection with No collection. Moving an album into Favorites makes it a category there.

### Merge into (an album's menu)

An album's menu

Merge into in an album's menu, or under Album… above an album shown, puts the album's photos into another album of its shelf (photos, video, music or books) and deletes the album merged, after asking; the files stay where they are.

### Merge into (a collection's menu)

A collection's menu

Merge into in a collection's menu, or under Collection… above a collection shown, moves its albums and photos into another collection of its shelf, or into a new one named Merged collection, and deletes the collection merged, after asking; no file changes. Merging more collections into that one gathers them all.

### Delete album…

An album's menu

Deleting an album or a collection deletes only its list; the photos stay where they are. Favorites cannot be deleted.

Also shown as: Delete collection…
