//! Every menu as it reads, top to bottom: each list of rows in groups, which rules separate.
//! The usual order of viewers: what is used most comes first within its menu, related rows stay
//! together, and rare or administrative rows (Properties, Exit, Settings, About) close the menu.
//! A row may word its command or show its keys its own way in one list (`titled`, `keyed`).
use super::{Command as C, Menu, Slot};

/// One row of a list.
#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    pub(super) command: C,
    pub(super) title: Option<&'static str>,
    pub(super) keys: Option<&'static str>,
    /// Shown only while it can run, as a row that belongs to a moment, such as split view's.
    pub(super) of_the_moment: bool,
    /// Shown only for a video, where a photo has another way to the same.
    pub(super) for_video: bool,
}

const fn row(command: C) -> Row {
    Row {
        command,
        title: None,
        keys: None,
        of_the_moment: false,
        for_video: false,
    }
}

impl Row {
    const fn titled(self, title: &'static str) -> Self {
        Self {
            title: Some(title),
            ..self
        }
    }
    const fn keyed(self, keys: &'static str) -> Self {
        Self {
            keys: Some(keys),
            ..self
        }
    }
    const fn of_the_moment(self) -> Self {
        Self {
            of_the_moment: true,
            ..self
        }
    }
    const fn for_video(self) -> Self {
        Self {
            for_video: true,
            ..self
        }
    }
}

/// A list of rows in groups.
pub(super) struct Layout {
    pub(super) slot: Slot,
    pub(super) groups: &'static [&'static [Row]],
}

const fn list(slot: Slot, groups: &'static [&'static [Row]]) -> Layout {
    Layout { slot, groups }
}

/// Each list once.
pub(super) const LAYOUT: &[Layout] = &[
    list(
        Slot::Menu(Menu::File),
        &[
            &[
                row(C::OpenFolder),
                row(C::OpenPhoto),
                row(C::AddPhotos),
                row(C::Recent),
            ],
            &[row(C::SaveOver), row(C::SaveCopy)],
            &[row(C::Print)],
            &[
                row(C::SendTo),
                row(C::UploadTo),
                row(C::OpenWith),
                row(C::ShowInFolder),
            ],
            &[row(C::MoveFiles)],
            &[row(C::ImportScanner), row(C::ImportDisc)],
            &[row(C::Properties)],
            &[row(C::Exit)],
        ],
    ),
    list(
        Slot::Menu(Menu::Edit),
        &[
            &[row(C::Undo), row(C::Redo), row(C::ResetEdits)],
            &[row(C::CopyImage), row(C::CopyFile), row(C::CopyPath)],
            &[
                row(C::SelectAll),
                row(C::SelectNone),
                row(C::InvertSelection),
            ],
            &[row(C::Find)],
            &[
                row(C::Rename),
                row(C::MoveToTrash),
                row(C::EditTags),
                row(C::EditMetadata),
            ],
        ],
    ),
    list(
        Slot::Menu(Menu::View),
        &[
            &[row(C::PhotosAs), row(C::Zoom)],
            &[
                row(C::SortBy),
                row(C::GroupBy),
                row(C::SortAlbumsBy),
                row(C::IncludeSubfolders),
            ],
            &[row(C::FullScreen), row(C::Slideshow), row(C::Compare)],
            &[
                row(C::PreviousFrame).of_the_moment(),
                row(C::NextFrame).of_the_moment(),
                row(C::PlayFrames).of_the_moment().keyed("Space"),
                row(C::ScanContrast),
                row(C::ThreePlanes),
            ],
            &[row(C::GridSize), row(C::SplitView)],
            &[row(C::ToolbarsPanels), row(C::ClearFilters)],
            &[row(C::Theme)],
        ],
    ),
    list(
        Slot::Menu(Menu::Library),
        &[
            &[row(C::GoTo)],
            &[
                row(C::NewAlbum),
                row(C::AlbumsByPatient).of_the_moment(),
                row(C::RenameAnAlbum),
                row(C::MoveAnAlbum),
                row(C::MergeAnAlbum),
                row(C::DeleteAnAlbum),
            ],
            &[
                row(C::NewCollection),
                row(C::RenameACollection),
                row(C::MergeACollection),
                row(C::DeleteACollection),
            ],
            &[row(C::FindMissing), row(C::ArrangeCollections)],
        ],
    ),
    list(
        Slot::Sub(C::GoTo),
        &[
            &[
                row(C::BrowsePhotos),
                row(C::BrowseAlbums),
                row(C::BrowseCollections),
                row(C::BrowseTags),
                row(C::BrowseDates),
                row(C::BrowseMap),
                row(C::BrowsePeople),
            ],
            &[row(C::BrowseMusic), row(C::BrowseBooks)],
        ],
    ),
    list(
        Slot::Menu(Menu::Image),
        &[
            &[row(C::EditPhoto)],
            &[row(C::Rotate), row(C::Crop), row(C::Resize)],
            &[row(C::Adjust), row(C::Effects), row(C::RedEye)],
            &[row(C::Selection), row(C::Drawing)],
            &[row(C::Scans), row(C::Channels), row(C::SetDpi)],
            &[row(C::Properties)],
            &[row(C::SetBackground)],
        ],
    ),
    list(
        Slot::Menu(Menu::Tools),
        &[
            &[row(C::BatchActions)],
            &[row(C::DuplicateTools)],
            &[row(C::JoinImages), row(C::Panorama)],
            &[row(C::RecognizeText), row(C::Translate), row(C::Assistant)],
            &[
                row(C::Clean),
                row(C::WithoutPatient),
                row(C::FileStructure),
                row(C::OpenHex),
                row(C::PixelInfo),
                row(C::Measure),
            ],
            #[cfg(feature = "stegocode")]
            &[row(C::Stegocode)],
            &[
                row(C::Plugins),
                row(C::FaceModels),
                row(C::FileAssociations),
                row(C::Settings),
            ],
        ],
    ),
    list(
        Slot::Menu(Menu::Help),
        &[
            &[row(C::Manual), row(C::Shortcuts)],
            &[row(C::Support), row(C::ReportBug), row(C::CheckUpdates)],
            &[row(C::About)],
        ],
    ),
    // The menu of a right click on a photo: what is done to one photo most, first.
    list(
        Slot::Photo,
        &[
            &[
                row(C::ViewPreview).titled("Open in preview").keyed("Enter"),
                row(C::FullScreen),
                row(C::OpenWith),
                row(C::ShowInFolder),
            ],
            // Turning and every other change to a photo is in Edit photo…; a video only turns.
            &[
                row(C::EditPhoto),
                row(C::Rotate).for_video(),
                row(C::SaveOver).for_video(),
                row(C::VideoFrame),
            ],
            &[row(C::CopyImage), row(C::CopyFile), row(C::CopyPath)],
            &[
                row(C::ToggleStar),
                row(C::AddToAlbum),
                row(C::RemoveFromAlbum).of_the_moment(),
                row(C::Tags),
            ],
            &[row(C::SendTo), row(C::Print), row(C::SetBackground)],
            &[
                row(C::Rename),
                row(C::MoveToTrash),
                row(C::MoveFiles),
                row(C::CopyAcross).of_the_moment(),
                row(C::MoveAcross).of_the_moment(),
                row(C::SaveCopy),
                row(C::ConvertOne),
                row(C::CompressPdf),
                row(C::PdfPages),
            ],
            &[
                row(C::Compare),
                row(C::JoinImages),
                row(C::PhotosPdf),
                row(C::FindFace),
            ],
            &[row(C::HideInStegocode)],
            &[row(C::Clean), row(C::WithoutPatient), row(C::EditMetadata)],
            &[row(C::Properties)],
        ],
    ),
    list(
        Slot::Album,
        &[
            &[
                row(C::OpenAlbum),
                row(C::AlbumProperties),
                row(C::PlaceAlbum),
                row(C::MergeAlbum),
            ],
            &[row(C::DeleteAlbum)],
        ],
    ),
    list(
        Slot::Collection,
        &[&[
            row(C::RenameCollection),
            row(C::MergeCollection),
            row(C::DeleteCollection),
        ]],
    ),
    list(Slot::Title, &[&[row(C::ToggleMenu)]]),
    // Submenus.
    list(
        Slot::Sub(C::UploadTo),
        &[&[
            row(C::UploadPinterest),
            row(C::UploadDeviantart),
            row(C::UploadFlickr),
        ]],
    ),
    list(
        Slot::Sub(C::Tags),
        &[&[row(C::EditTags).titled("Add tag…"), row(C::RemoveTags)]],
    ),
    list(
        Slot::Sub(C::PhotosAs),
        &[&[
            row(C::ViewGrid),
            row(C::ViewList),
            row(C::ViewTable),
            row(C::ViewPreview),
            row(C::ViewLarge),
        ]],
    ),
    list(
        Slot::Sub(C::Zoom),
        &[
            &[row(C::ZoomFit), row(C::ZoomActual)],
            &[row(C::ZoomIn), row(C::ZoomOut)],
        ],
    ),
    list(
        Slot::Sub(C::SortBy),
        &[
            &[
                row(C::SortName),
                row(C::SortKind),
                row(C::SortDate),
                row(C::SortModified),
                row(C::SortSize),
                row(C::SortFormat),
                row(C::SortPath),
            ],
            &[
                row(C::SortPixels),
                row(C::SortOrientation),
                row(C::SortAspect),
            ],
            &[
                row(C::SortPatient).of_the_moment(),
                row(C::SortSeries).of_the_moment(),
                row(C::SortModality).of_the_moment(),
                row(C::SortBodyPart).of_the_moment(),
            ],
            &[row(C::SortAscending), row(C::SortDescending)],
            &[row(C::ThenBy)],
        ],
    ),
    list(
        Slot::Sub(C::ScanContrast),
        &[
            &[row(C::ContrastFile), row(C::ContrastWhole)],
            &[
                row(C::ContrastBone),
                row(C::ContrastLung),
                row(C::ContrastBrain),
                row(C::ContrastSoft),
            ],
            &[row(C::ContrastDrag)],
        ],
    ),
    list(
        Slot::Sub(C::ThenBy),
        &[
            &[row(C::ThenNone)],
            &[
                row(C::ThenName),
                row(C::ThenKind),
                row(C::ThenDate),
                row(C::ThenModified),
                row(C::ThenSize),
                row(C::ThenFormat),
                row(C::ThenPath),
            ],
            &[
                row(C::ThenPixels),
                row(C::ThenOrientation),
                row(C::ThenAspect),
            ],
            &[
                row(C::ThenPatient).of_the_moment(),
                row(C::ThenSeries).of_the_moment(),
                row(C::ThenModality).of_the_moment(),
                row(C::ThenBodyPart).of_the_moment(),
            ],
            &[row(C::ThenAscending), row(C::ThenDescending)],
        ],
    ),
    list(
        Slot::Sub(C::GroupBy),
        &[
            &[row(C::GroupNone)],
            &[
                row(C::GroupLetter),
                row(C::GroupKind),
                row(C::GroupTaken),
                row(C::GroupModified),
                row(C::GroupSize),
                row(C::GroupFormat),
                row(C::GroupFolder),
            ],
            &[
                row(C::GroupPixels),
                row(C::GroupOrientation),
                row(C::GroupAspect),
            ],
            &[
                row(C::GroupPatient).of_the_moment(),
                row(C::GroupStudy).of_the_moment(),
                row(C::GroupSeries).of_the_moment(),
                row(C::GroupModality).of_the_moment(),
                row(C::GroupBodyPart).of_the_moment(),
            ],
            &[row(C::GroupsCollapse), row(C::GroupsExpand)],
        ],
    ),
    list(
        Slot::Sub(C::GroupTaken),
        &[&[row(C::GroupYear), row(C::GroupMonth), row(C::GroupDay)]],
    ),
    list(
        Slot::Sub(C::GroupModified),
        &[&[
            row(C::GroupModifiedYear).titled("Year"),
            row(C::GroupModifiedMonth).titled("Month"),
            row(C::GroupModifiedDay).titled("Day"),
        ]],
    ),
    // The Group choice beside the search field: the groupings at their numbers.
    list(
        Slot::Choice(C::GroupBy),
        &[&[
            row(C::GroupNone),
            row(C::GroupYear).titled("Year taken"),
            row(C::GroupMonth).titled("Month taken"),
            row(C::GroupDay).titled("Day taken"),
            row(C::GroupFolder),
            row(C::GroupModifiedYear),
            row(C::GroupModifiedMonth),
            row(C::GroupModifiedDay),
            row(C::GroupSize),
            row(C::GroupFormat),
            row(C::GroupPixels),
            row(C::GroupOrientation),
            row(C::GroupAspect),
            row(C::GroupLetter),
            row(C::GroupKind),
            row(C::GroupPatient),
            row(C::GroupStudy),
            row(C::GroupSeries),
            row(C::GroupModality),
            row(C::GroupBodyPart),
        ]],
    ),
    list(
        Slot::Sub(C::SortAlbumsBy),
        &[&[
            row(C::AlbumSortName),
            row(C::AlbumSortDate),
            row(C::AlbumSortFolder),
            row(C::AlbumSortCategory),
        ]],
    ),
    list(
        Slot::Sub(C::GridSize),
        &[
            &[row(C::ShowGrid)],
            &[
                row(C::Grid8),
                row(C::Grid16),
                row(C::Grid32),
                row(C::Grid64),
                row(C::Grid128),
                row(C::GridCustom),
            ],
            &[row(C::GridSmaller), row(C::GridLarger)],
        ],
    ),
    list(
        Slot::Sub(C::SplitView),
        &[
            &[row(C::SplitHorizontal), row(C::SplitVertical)],
            &[row(C::CopyAcross), row(C::MoveAcross)],
        ],
    ),
    list(
        Slot::Sub(C::Drawing),
        &[
            &[row(C::Draw), row(C::AddText), row(C::AddWatermark)],
            &[row(C::AddSignature), row(C::Signature)],
        ],
    ),
    list(
        Slot::Sub(C::DuplicateTools),
        &[&[row(C::Duplicates), row(C::TrashCopies)]],
    ),
    list(
        Slot::Sub(C::ToolbarsPanels),
        &[
            &[
                row(C::ToggleFolders),
                row(C::ToggleCollections),
                row(C::ToggleDetails),
                row(C::ToggleSearchBar),
                row(C::ToggleToolbar),
                row(C::ToggleFilmstrip),
                row(C::ToggleStatusBar),
                row(C::ToggleShelves),
                row(C::ToggleMenu),
                row(C::FilterBar),
            ],
            &[row(C::ShowAllBars), row(C::ResetBars)],
            &[row(C::CustomizeToolbar)],
        ],
    ),
    list(
        Slot::Sub(C::Theme),
        &[&[
            row(C::ThemeGraphite),
            row(C::ThemeLight),
            row(C::ThemeNight),
            row(C::ThemeOcean),
        ]],
    ),
    list(
        Slot::Sub(C::Rotate),
        &[
            &[
                row(C::RotateLeft),
                row(C::RotateRight),
                row(C::RotateHalf),
                row(C::RotateAuto),
            ],
            &[row(C::FlipHorizontal), row(C::FlipVertical)],
        ],
    ),
    list(
        Slot::Sub(C::Adjust),
        &[
            &[
                row(C::Colours),
                row(C::Saturation),
                row(C::Gamma),
                row(C::Sharpen),
                row(C::LevelsCurves),
                row(C::Exposure),
                row(C::HighlightsShadows),
                row(C::WhiteBalance),
                row(C::Vibrance),
            ],
            &[row(C::AutoLevel), row(C::ReplaceColour)],
            &[
                row(C::FilterMono),
                row(C::FilterSepia),
                row(C::FilterWarm),
                row(C::FilterCool),
                row(C::FilterNegative),
            ],
        ],
    ),
    list(
        Slot::Sub(C::Selection),
        &[
            &[
                row(C::SelectRectangle),
                row(C::SelectEllipse),
                row(C::SelectLasso),
                row(C::SelectPolygon),
            ],
            &[row(C::RemoveBackground), row(C::CutOut)],
        ],
    ),
    list(
        Slot::Sub(C::BatchActions),
        &[
            &[
                row(C::ConvertAll),
                row(C::RenameAll),
                row(C::BatchResize),
                row(C::BatchRotate),
                row(C::BatchTurnVideos),
                row(C::BatchClean),
                row(C::BatchWithoutPatient),
                row(C::BatchWatermark),
            ],
            &[row(C::Batch)],
        ],
    ),
    list(
        Slot::Sub(C::Scans),
        &[&[
            row(C::AutoCrop),
            row(C::Straighten),
            row(C::Perspective),
            row(C::SplitScans),
        ]],
    ),
    list(
        Slot::Sub(C::Channels),
        &[&[
            row(C::SwapColours),
            row(C::ExtractChannel),
            row(C::RemoveAlpha),
        ]],
    ),
    list(
        Slot::Sub(C::SwapColours),
        &[&[
            row(C::SwapRbg),
            row(C::SwapBgr),
            row(C::SwapBrg),
            row(C::SwapGrb),
            row(C::SwapGbr),
        ]],
    ),
    list(
        Slot::Sub(C::ExtractChannel),
        &[&[
            row(C::ChannelRed),
            row(C::ChannelGreen),
            row(C::ChannelBlue),
            row(C::ChannelAlpha),
        ]],
    ),
];
