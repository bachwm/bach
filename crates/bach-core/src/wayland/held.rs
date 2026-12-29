use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;

pub const DOORS: usize = 64;
pub const OUTPUTS: usize = 64;
pub const SURFACES: usize = 256;
pub const REGIONS: usize = 256;
pub const SUBSURFACES: usize = 256;
pub const POOLS: usize = 64;
pub const BUFFERS: usize = 1024;
pub const SHELLS: usize = 1024;
pub const DEVICES: usize = 32;
pub const VIEWS: usize = 4 * SURFACES;
pub const CARDS: usize = 512;
pub const PLANS: usize = 128;
pub const TIMELINES: usize = 2 * CARDS;
pub const FILES_OF_A_CARD: usize = 4;
pub const ALL_SURFACES: usize = 4096;
pub const ALL_FILES: usize = 16384;
pub const RESERVE: u64 = 512;
pub const SHARE: usize = 4;
pub const FILES_OF_A_SURFACE: usize = 3;
pub const COMMITS: usize = 1024;
pub const BESIDE_LABELS: usize = 8;
pub const PICTURES_OF_A_LABEL: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Door,
    Output,
    Surface,
    Region,
    Subsurface,
    Pool,
    Buffer,
    Shell,
    Device,
    View,
    Card,
    Plan,
    Timeline,
}

impl Kind {
    pub fn files(self) -> usize {
        match self {
            Kind::Pool | Kind::Buffer | Kind::Timeline => 1,
            Kind::Card | Kind::Plan => FILES_OF_A_CARD,
            Kind::Door
            | Kind::Output
            | Kind::Surface
            | Kind::Region
            | Kind::Subsurface
            | Kind::Shell
            | Kind::Device
            | Kind::View => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub doors: usize,
    pub outputs: usize,
    pub surfaces: usize,
    pub regions: usize,
    pub subsurfaces: usize,
    pub pools: usize,
    pub buffers: usize,
    pub shells: usize,
    pub devices: usize,
    pub views: usize,
    pub cards: usize,
    pub plans: usize,
    pub timelines: usize,
    pub all_surfaces: usize,
    pub all_files: usize,
    pub commits: usize,
}

impl Limits {
    pub fn with_room_for(files: u64) -> Limits {
        let spare = usize::try_from(files.saturating_sub(RESERVE)).unwrap_or(usize::MAX);
        let all_surfaces = (spare / (FILES_OF_A_SURFACE + 1)).min(ALL_SURFACES);
        let all_files = (spare - FILES_OF_A_SURFACE * all_surfaces).min(ALL_FILES);
        let share = |all: usize| (all / SHARE).max(1);
        Limits {
            doors: DOORS,
            outputs: OUTPUTS,
            surfaces: SURFACES.min(share(all_surfaces)),
            regions: REGIONS,
            subsurfaces: SUBSURFACES,
            pools: POOLS.min(share(all_files)),
            buffers: BUFFERS.min(share(all_files)),
            shells: SHELLS,
            devices: DEVICES,
            views: VIEWS,
            cards: CARDS.min((share(all_files) / FILES_OF_A_CARD).max(1)),
            plans: PLANS.min((share(all_files) / FILES_OF_A_CARD).max(1)),
            timelines: TIMELINES.min(share(all_files)),
            all_surfaces,
            all_files,
            commits: COMMITS.min(share(all_files)),
        }
    }

    pub fn labels(&self) -> u32 {
        let surfaces = self.surfaces.saturating_sub(BESIDE_LABELS);
        let buffers = self.buffers.saturating_sub(BESIDE_LABELS) / PICTURES_OF_A_LABEL;
        u32::try_from(surfaces.min(buffers)).unwrap_or(u32::MAX)
    }

    pub fn short_of_files(&self, files: u64) -> Option<String> {
        (self.all_surfaces < ALL_SURFACES || self.all_files < ALL_FILES).then(|| {
            format!(
                "this process may open only {files} files, so all apps together may hold {} surfaces and {} files of pictures",
                self.all_surfaces, self.all_files
            )
        })
    }

    fn of(&self, kind: Kind) -> usize {
        match kind {
            Kind::Door => self.doors,
            Kind::Output => self.outputs,
            Kind::Surface => self.surfaces,
            Kind::Region => self.regions,
            Kind::Subsurface => self.subsurfaces,
            Kind::Pool => self.pools,
            Kind::Buffer => self.buffers,
            Kind::Shell => self.shells,
            Kind::Device => self.devices,
            Kind::View => self.views,
            Kind::Card => self.cards,
            Kind::Plan => self.plans,
            Kind::Timeline => self.timelines,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub doors: usize,
    pub outputs: usize,
    pub surfaces: usize,
    pub regions: usize,
    pub subsurfaces: usize,
    pub pools: usize,
    pub buffers: usize,
    pub shells: usize,
    pub devices: usize,
    pub views: usize,
    pub cards: usize,
    pub plans: usize,
    pub timelines: usize,
}

impl Tally {
    fn of(&mut self, kind: Kind) -> &mut usize {
        match kind {
            Kind::Door => &mut self.doors,
            Kind::Output => &mut self.outputs,
            Kind::Surface => &mut self.surfaces,
            Kind::Region => &mut self.regions,
            Kind::Subsurface => &mut self.subsurfaces,
            Kind::Pool => &mut self.pools,
            Kind::Buffer => &mut self.buffers,
            Kind::Shell => &mut self.shells,
            Kind::Device => &mut self.devices,
            Kind::View => &mut self.views,
            Kind::Card => &mut self.cards,
            Kind::Plan => &mut self.plans,
            Kind::Timeline => &mut self.timelines,
        }
    }

    fn files(&self) -> usize {
        self.pools + self.buffers + self.timelines + FILES_OF_A_CARD * (self.cards + self.plans)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    Each(Kind, usize),
    AllSurfaces(usize),
    AllFiles(usize),
    Frames(usize),
    Feedbacks(usize),
    Commits(usize),
    Unfinished(usize),
    Untold,
    Kept,
    AllWindows(usize),
    AllPanels(usize),
    Kinds(u32),
    KindName(usize),
}

impl fmt::Display for Over {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Over::Each(Kind::Door, most) => {
                write!(f, "it opened more than {most} doors to Bach's services")
            }
            Over::Each(Kind::Output, most) => {
                write!(f, "it opened the monitors more than {most} times")
            }
            Over::Each(Kind::Surface, most) => write!(f, "it holds more than {most} surfaces"),
            Over::Each(Kind::Region, most) => write!(f, "it holds more than {most} regions"),
            Over::Each(Kind::Subsurface, most) => {
                write!(f, "it holds more than {most} subsurfaces")
            }
            Over::Each(Kind::Pool, most) => {
                write!(f, "it holds more than {most} shared-memory pools")
            }
            Over::Each(Kind::Buffer, most) => write!(f, "it holds more than {most} buffers"),
            Over::Each(Kind::Shell, most) => write!(
                f,
                "it holds more than {most} windows, popups, panels and the objects they are made with"
            ),
            Over::Each(Kind::Device, most) => write!(
                f,
                "it holds more than {most} keyboards, pointers, copies and other devices"
            ),
            Over::Each(Kind::View, most) => write!(
                f,
                "it holds more than {most} viewports, scales, title bar choices, picture formats and synchronizations for its surfaces"
            ),
            Over::Each(Kind::Card, most) => write!(
                f,
                "it holds more than {most} pictures drawn by the graphics card"
            ),
            Over::Each(Kind::Plan, most) => write!(
                f,
                "it describes more than {most} pictures of the graphics card at once"
            ),
            Over::Each(Kind::Timeline, most) => write!(
                f,
                "it holds more than {most} timelines of the graphics card"
            ),
            Over::AllWindows(most) => {
                write!(f, "all apps together already hold {most} windows")
            }
            Over::AllPanels(most) => write!(
                f,
                "all apps together already hold {most} bars, launchers and other panels"
            ),
            Over::AllSurfaces(most) => {
                write!(f, "all apps together already hold {most} surfaces")
            }
            Over::AllFiles(most) => {
                write!(f, "all apps together already hold {most} files of pictures")
            }
            Over::Frames(most) => write!(
                f,
                "it asked for more than {most} frames of one surface without showing one"
            ),
            Over::Feedbacks(most) => write!(
                f,
                "it asked more than {most} times when one surface is shown without waiting for an answer"
            ),
            Over::Commits(most) => write!(
                f,
                "more than {most} of its commits were left waiting inside Bach, which is a fault of Bach's"
            ),
            Over::Unfinished(most) => write!(
                f,
                "more than {most} of its commits wait for pictures its graphics card has not finished"
            ),
            Over::Untold => write!(
                f,
                "the kernel cannot tell Bach when its picture is finished"
            ),
            Over::Kept => write!(
                f,
                "the graphics card cannot tell it that Bach has read its picture"
            ),
            Over::Kinds(most) => write!(f, "it offered more than {most} kinds of data in one copy"),
            Over::KindName(most) => write!(f, "it named a kind of data in more than {most} bytes"),
        }
    }
}

pub struct Held<C> {
    limits: Limits,
    apps: HashMap<C, Tally>,
    surfaces: usize,
    files: usize,
    queued: usize,
}

impl<C: Clone + Eq + Hash> Held<C> {
    pub fn new(limits: Limits) -> Held<C> {
        Held {
            limits,
            apps: HashMap::new(),
            surfaces: 0,
            files: 0,
            queued: 0,
        }
    }

    pub fn queued(&mut self, commits: usize) -> Result<(), Over> {
        self.queued = commits;
        self.fits()
    }

    fn fits(&self) -> Result<(), Over> {
        if self.files + self.queued > self.limits.all_files {
            return Err(Over::AllFiles(self.limits.all_files));
        }
        Ok(())
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    pub fn made(&mut self, app: &C, kind: Kind) -> Result<(), Over> {
        let tally = self.apps.entry(app.clone()).or_default();
        let count = tally.of(kind);
        *count += 1;
        let own = *count;
        self.surfaces += usize::from(kind == Kind::Surface);
        self.files += kind.files();
        if own > self.limits.of(kind) {
            return Err(Over::Each(kind, self.limits.of(kind)));
        }
        match kind {
            Kind::Surface if self.surfaces > self.limits.all_surfaces => {
                Err(Over::AllSurfaces(self.limits.all_surfaces))
            }
            _ if kind.files() > 0 => self.fits(),
            _ => Ok(()),
        }
    }

    pub fn gone(&mut self, app: &C, kind: Kind) {
        let Some(tally) = self.apps.get_mut(app) else {
            return;
        };
        let count = tally.of(kind);
        if *count == 0 {
            return;
        }
        *count -= 1;
        let surface = usize::from(kind == Kind::Surface);
        self.surfaces = self.surfaces.saturating_sub(surface);
        self.files = self.files.saturating_sub(kind.files());
        if *tally == Tally::default() {
            self.apps.remove(app);
        }
    }

    pub fn forgets_outputs(&mut self) {
        self.apps.retain(|_, tally| {
            tally.outputs = 0;
            *tally != Tally::default()
        });
    }

    pub fn keep(&mut self, mut stays: impl FnMut(&C) -> bool) {
        let mut surfaces = 0;
        let mut files = 0;
        self.apps.retain(|app, tally| {
            let stays = stays(app);
            if !stays {
                surfaces += tally.surfaces;
                files += tally.files();
            }
            stays
        });
        self.surfaces = self.surfaces.saturating_sub(surfaces);
        self.files = self.files.saturating_sub(files);
    }

    pub fn has(&self, app: &C) -> bool {
        self.apps.contains_key(app)
    }

    #[cfg(test)]
    pub fn of(&self, app: &C) -> Tally {
        self.apps.get(app).copied().unwrap_or_default()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.apps.is_empty() && self.surfaces == 0 && self.files == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [Kind; 13] = [
        Kind::Door,
        Kind::Output,
        Kind::Surface,
        Kind::Region,
        Kind::Subsurface,
        Kind::Pool,
        Kind::Buffer,
        Kind::Shell,
        Kind::Device,
        Kind::View,
        Kind::Card,
        Kind::Plan,
        Kind::Timeline,
    ];

    fn small() -> Limits {
        Limits {
            doors: 2,
            outputs: 2,
            surfaces: 3,
            regions: 3,
            subsurfaces: 3,
            pools: 2,
            buffers: 4,
            shells: 3,
            devices: 2,
            views: 2,
            cards: 1,
            plans: 1,
            timelines: 2,
            all_surfaces: 5,
            all_files: 7,
            commits: 3,
        }
    }

    fn roomy() -> Limits {
        Limits {
            all_files: 40,
            ..small()
        }
    }

    #[test]
    fn what_an_app_makes_is_counted_and_given_back_when_it_goes() {
        let mut held = Held::new(roomy());
        for kind in KINDS {
            assert_eq!(held.made(&1, kind), Ok(()));
        }
        assert_eq!(
            held.of(&1),
            Tally {
                doors: 1,
                outputs: 1,
                surfaces: 1,
                regions: 1,
                subsurfaces: 1,
                pools: 1,
                buffers: 1,
                shells: 1,
                devices: 1,
                views: 1,
                cards: 1,
                plans: 1,
                timelines: 1,
            }
        );
        assert!(!held.is_empty());
        for kind in KINDS {
            held.gone(&1, kind);
        }
        assert_eq!(held.of(&1), Tally::default());
        assert!(held.is_empty());
    }

    #[test]
    fn the_one_too_many_of_each_kind_is_refused_and_only_for_that_app() {
        for kind in KINDS {
            let limits = roomy();
            let most = limits.of(kind);
            let mut held = Held::new(limits);
            for _ in 0..most {
                assert_eq!(held.made(&1, kind), Ok(()), "{kind:?}");
            }
            assert_eq!(held.made(&1, kind), Err(Over::Each(kind, most)), "{kind:?}");
            assert_eq!(held.made(&2, kind), Ok(()), "{kind:?}");
        }
    }

    #[test]
    fn forgotten_outputs_leave_room_for_as_many_again_and_nothing_else_changes() {
        let mut held = Held::new(small());
        assert_eq!(held.made(&1, Kind::Door), Ok(()));
        for _ in 0..3 {
            for app in [1, 2] {
                for _ in 0..2 {
                    assert_eq!(held.made(&app, Kind::Output), Ok(()));
                }
            }
            held.forgets_outputs();
        }
        let door = Tally {
            doors: 1,
            ..Tally::default()
        };
        assert_eq!(held.of(&1), door);
        held.gone(&1, Kind::Output);
        assert_eq!(held.of(&1), door);
        for _ in 0..2 {
            assert_eq!(held.made(&1, Kind::Output), Ok(()));
        }
        held.gone(&1, Kind::Output);
        assert_eq!(held.made(&1, Kind::Output), Ok(()));
        let over = Over::Each(Kind::Output, 2);
        assert_eq!(held.made(&1, Kind::Output), Err(over));
        held.forgets_outputs();
        held.gone(&1, Kind::Door);
        assert!(held.is_empty());
    }

    #[test]
    fn the_app_that_takes_the_last_room_of_all_is_refused_though_it_holds_little() {
        let mut held = Held::new(small());
        for _ in 0..3 {
            assert_eq!(held.made(&1, Kind::Surface), Ok(()));
        }
        for _ in 0..2 {
            assert_eq!(held.made(&2, Kind::Surface), Ok(()));
        }
        assert_eq!(held.made(&3, Kind::Surface), Err(Over::AllSurfaces(5)));
        assert_eq!(held.made(&1, Kind::Region), Ok(()));
    }

    #[test]
    fn pools_and_buffers_share_one_room_of_all() {
        let mut held = Held::new(small());
        for _ in 0..2 {
            assert_eq!(held.made(&1, Kind::Pool), Ok(()));
        }
        for _ in 0..4 {
            assert_eq!(held.made(&1, Kind::Buffer), Ok(()));
        }
        assert_eq!(held.made(&2, Kind::Pool), Ok(()));
        assert_eq!(held.made(&2, Kind::Buffer), Err(Over::AllFiles(7)));
        held.gone(&1, Kind::Buffer);
        held.gone(&2, Kind::Buffer);
        assert_eq!(held.made(&2, Kind::Buffer), Ok(()));
    }

    #[test]
    fn a_picture_of_the_graphics_card_and_its_description_take_the_room_of_four_files() {
        for kind in [Kind::Card, Kind::Plan] {
            let mut held = Held::new(small());
            assert_eq!(held.made(&1, kind), Ok(()));
            for _ in 0..3 {
                assert_eq!(held.made(&2, Kind::Buffer), Ok(()));
            }
            assert_eq!(held.made(&2, Kind::Buffer), Err(Over::AllFiles(7)));
            held.gone(&2, Kind::Buffer);
            held.gone(&1, kind);
            for _ in 0..2 {
                assert_eq!(held.made(&3, Kind::Pool), Ok(()));
                assert_eq!(held.made(&3, Kind::Buffer), Ok(()));
            }
            held.keep(|app| *app != 3);
            assert_eq!(held.made(&1, kind), Ok(()));
            held.keep(|_| false);
            assert!(held.is_empty());
        }
    }

    #[test]
    fn commits_that_wait_take_room_of_the_files_of_all() {
        let mut held = Held::new(small());
        for _ in 0..4 {
            assert_eq!(held.made(&1, Kind::Buffer), Ok(()));
        }
        assert_eq!(held.queued(3), Ok(()));
        assert_eq!(held.queued(4), Err(Over::AllFiles(7)));
        assert_eq!(held.queued(3), Ok(()));
        assert_eq!(held.made(&2, Kind::Pool), Err(Over::AllFiles(7)));
        assert_eq!(held.made(&2, Kind::Region), Ok(()));
        held.gone(&2, Kind::Pool);
        assert_eq!(held.queued(0), Ok(()));
        assert_eq!(held.made(&2, Kind::Pool), Ok(()));
    }

    #[test]
    fn an_app_that_left_gives_all_its_room_back_at_once() {
        let mut held = Held::new(small());
        for _ in 0..3 {
            assert_eq!(held.made(&1, Kind::Surface), Ok(()));
        }
        assert_eq!(held.made(&1, Kind::Pool), Ok(()));
        assert_eq!(held.made(&2, Kind::Surface), Ok(()));
        held.keep(|app| *app != 1);
        assert_eq!(held.of(&1), Tally::default());
        assert_eq!(held.of(&2).surfaces, 1);
        for _ in 0..2 {
            assert_eq!(held.made(&2, Kind::Surface), Ok(()));
        }
        assert_eq!(held.made(&3, Kind::Surface), Ok(()));
        assert_eq!(held.made(&3, Kind::Surface), Ok(()));
        assert_eq!(held.made(&3, Kind::Surface), Err(Over::AllSurfaces(5)));
    }

    #[test]
    fn what_goes_after_its_app_was_forgotten_takes_nothing_from_the_others() {
        let mut held = Held::new(small());
        assert_eq!(held.made(&1, Kind::Surface), Ok(()));
        assert_eq!(held.made(&1, Kind::Buffer), Ok(()));
        assert_eq!(held.made(&2, Kind::Surface), Ok(()));
        assert_eq!(held.made(&2, Kind::Buffer), Ok(()));
        held.keep(|app| *app != 1);
        held.gone(&1, Kind::Surface);
        held.gone(&1, Kind::Buffer);
        held.gone(&2, Kind::Region);
        assert_eq!(held.of(&2).surfaces, 1);
        assert_eq!(held.of(&2).buffers, 1);
        held.gone(&2, Kind::Surface);
        held.gone(&2, Kind::Buffer);
        held.gone(&2, Kind::Buffer);
        assert!(held.is_empty());
    }

    #[test]
    fn a_process_with_room_for_few_files_gives_each_app_a_share() {
        let roomy = Limits::with_room_for(524_288);
        assert_eq!(
            (roomy.all_surfaces, roomy.surfaces),
            (ALL_SURFACES, SURFACES)
        );
        assert_eq!(
            (roomy.all_files, roomy.pools, roomy.buffers),
            (ALL_FILES, POOLS, BUFFERS)
        );
        assert_eq!(
            (roomy.cards, roomy.plans, roomy.commits),
            (CARDS, PLANS, COMMITS)
        );
        assert_eq!(roomy.short_of_files(524_288), None);
        assert_eq!(roomy.labels(), 248);
        let tight = Limits::with_room_for(1024);
        assert_eq!((tight.all_surfaces, tight.surfaces), (128, 32));
        assert_eq!((tight.all_files, tight.pools, tight.buffers), (128, 32, 32));
        assert_eq!((tight.cards, tight.plans, tight.commits), (8, 8, 32));
        assert_eq!(tight.labels(), 12);
        assert_eq!(
            tight.short_of_files(1024).unwrap(),
            "this process may open only 1024 files, so all apps together may hold 128 surfaces and 128 files of pictures"
        );
        let none = Limits::with_room_for(100);
        assert_eq!((none.all_surfaces, none.surfaces), (0, 1));
        assert_eq!((none.all_files, none.pools, none.buffers), (0, 1, 1));
        assert_eq!((none.cards, none.plans, none.commits), (1, 1, 1));
        assert_eq!(none.labels(), 0);
        let endless = Limits::with_room_for(u64::MAX);
        assert_eq!(
            (endless.all_surfaces, endless.all_files),
            (ALL_SURFACES, ALL_FILES)
        );
        let fewer_files = Limits::with_room_for(RESERVE + 20_000);
        assert_eq!(
            (fewer_files.all_surfaces, fewer_files.all_files),
            (ALL_SURFACES, 20_000 - FILES_OF_A_SURFACE * ALL_SURFACES)
        );
        assert!(fewer_files.short_of_files(RESERVE + 20_000).is_some());
        let fewer_surfaces = Limits::with_room_for(RESERVE + 10_000);
        assert_eq!(
            (fewer_surfaces.all_surfaces, fewer_surfaces.all_files),
            (2500, 2500)
        );
    }

    #[test]
    fn three_files_for_each_surface_and_the_pools_and_buffers_fit_what_the_process_may_open() {
        for files in (0..3000).chain([4096, 8192, 29_183, 29_184, 29_185, 65_536, 1_048_576]) {
            let limits = Limits::with_room_for(files);
            let spare = usize::try_from(files.saturating_sub(RESERVE)).unwrap();
            let all = (limits.all_surfaces, limits.all_files);
            let most = FILES_OF_A_SURFACE * all.0 + all.1;
            assert!(most <= spare, "{files}");
            assert!(most == spare || all == (ALL_SURFACES, ALL_FILES), "{files}");
            assert_eq!(all == (ALL_SURFACES, ALL_FILES), files >= 29_184, "{files}");
        }
    }

    #[test]
    fn every_reason_says_how_much_was_allowed() {
        for kind in KINDS {
            assert!(Over::Each(kind, 7).to_string().contains("more than 7"));
        }
        assert!(Over::AllSurfaces(9).to_string().contains("hold 9 surfaces"));
        assert!(Over::AllFiles(9).to_string().contains("hold 9 files"));
        assert!(Over::Frames(5).to_string().contains("more than 5 frames"));
        assert!(Over::Feedbacks(5).to_string().contains("more than 5 times"));
        assert!(
            Over::Commits(6)
                .to_string()
                .contains("more than 6 of its commits")
        );
        assert!(
            Over::Unfinished(8)
                .to_string()
                .contains("more than 8 of its commits wait")
        );
    }
}
