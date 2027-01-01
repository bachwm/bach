use std::collections::{BTreeMap, HashMap};
use std::os::fd::{AsFd, OwnedFd};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bach_kit::look::Faces;
use bach_locale::Texts;
use bach_signs::icons::{Folders, Icons, Places};
use bach_signs::tmux::Waits;
use bach_signs::{App, Signs, inside};
use bach_theme::Colours;
use bach_wm_model::WindowId;
use rustix::fs::{MemfdFlags, memfd_create};
use rustix::io::Errno;
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Proxy, QueueHandle};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;

use super::Tag;
use super::drawing::{self, Look, Picture, Shown};
use crate::say;
use crate::shell::Shell;

const LOOKS: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Life {
    over: Mutex<bool>,
}

impl Life {
    pub fn while_it_lasts(&self, does: impl FnOnce()) -> bool {
        let over = self.over.lock().unwrap_or_else(PoisonError::into_inner);
        if !*over {
            does();
        }
        !*over
    }

    pub fn ends(&self, last: impl FnOnce()) {
        let mut over = self.over.lock().unwrap_or_else(PoisonError::into_inner);
        *over = true;
        last();
    }
}

#[derive(Clone)]
pub struct Sheet {
    pub life: Arc<Life>,
    pub surface: WlSurface,
    pub viewport: Option<WpViewport>,
}

pub struct Wanted {
    pub sheet: Sheet,
    pub tag: Tag,
    pub scale: u32,
}

type Order = (Colours, Vec<Wanted>);

#[derive(Default)]
struct Board {
    wanted: Option<Order>,
    programs: BTreeMap<WindowId, String>,
    over: bool,
}

type Shared = Arc<(Mutex<Board>, Condvar)>;

pub struct Painter {
    board: Shared,
}

struct Studio {
    faces: Faces,
    texts: Texts,
    places: Places,
    signs: Signs,
    icons: Icons,
    looked: Option<Instant>,
    shm: WlShm,
    connection: Connection,
    handle: QueueHandle<Shell>,
    hung: HashMap<ObjectId, (Shown, u32)>,
    colours: Option<Colours>,
}

impl Painter {
    pub fn starts(
        places: Places,
        shm: WlShm,
        connection: Connection,
        handle: QueueHandle<Shell>,
    ) -> Option<Painter> {
        let board = Shared::default();
        let watched = Arc::clone(&board);
        let started = std::thread::Builder::new()
            .name("bach-wm-labels".to_string())
            .spawn(move || {
                let Some(faces) = Faces::built_in() else {
                    return;
                };
                let mut studio = Studio {
                    faces,
                    texts: Texts::of_the_overview(|name| std::env::var_os(name)),
                    places,
                    signs: Signs::default(),
                    icons: Icons::default(),
                    looked: None,
                    shm,
                    connection,
                    handle,
                    hung: HashMap::new(),
                    colours: None,
                };
                studio.looks();
                while let Some((colours, wanted)) = next(&watched) {
                    let programs = studio.paints(colours, wanted);
                    let mut board = locked(&watched);
                    board.programs = programs;
                }
            });
        match started {
            Ok(_) => Some(Painter { board }),
            Err(error) => {
                say(&format!("the overview has no labels: {error}"));
                None
            }
        }
    }

    pub fn paints(&self, colours: Colours, wanted: Vec<Wanted>) {
        locked(&self.board).wanted = Some((colours, wanted));
        self.board.1.notify_one();
    }

    pub fn programs(&self) -> BTreeMap<WindowId, String> {
        locked(&self.board).programs.clone()
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        locked(&self.board).over = true;
        self.board.1.notify_one();
    }
}

fn locked(shared: &Shared) -> MutexGuard<'_, Board> {
    shared.0.lock().unwrap_or_else(PoisonError::into_inner)
}

fn next(shared: &Shared) -> Option<Order> {
    let mut board = locked(shared);
    loop {
        if board.over {
            return None;
        }
        if let Some(wanted) = board.wanted.take() {
            return Some(wanted);
        }
        board = shared.1.wait(board).unwrap_or_else(PoisonError::into_inner);
    }
}

impl Studio {
    fn looks(&mut self) {
        if self.looked.is_some_and(|looked| looked.elapsed() < LOOKS) {
            return;
        }
        let known = self.icons.folders();
        let folders = Folders {
            own: Arc::new(self.places.own()),
            shipped: Arc::new(self.places.shipped()),
        };
        if folders != *known {
            self.icons = Icons::of(folders);
        }
        self.looked = Some(Instant::now());
    }

    fn paints(&mut self, colours: Colours, wanted: Vec<Wanted>) -> BTreeMap<WindowId, String> {
        self.looks();
        if self.colours.replace(colours) != Some(colours) {
            self.hung.clear();
        }
        let mut programs = BTreeMap::new();
        let mut panes = Waits::default();
        self.hung
            .retain(|id, _| wanted.iter().any(|one| one.sheet.surface.id() == *id));
        for Wanted { sheet, tag, scale } in wanted {
            let shown = (self.shown(&tag, (&mut programs, &mut panes)), scale);
            let id = sheet.surface.id();
            if self.hung.get(&id) == Some(&shown) {
                continue;
            }
            let look = Look {
                faces: &self.faces,
                texts: &self.texts,
                colours,
            };
            let Some(picture) = drawing::drawn(look, &shown.0, scale) else {
                continue;
            };
            match self.hangs(&sheet, &picture) {
                Ok(()) => {
                    self.hung.insert(id, shown);
                }
                Err(error) => {
                    say(&format!("cannot make a label for the overview: {error}"));
                    break;
                }
            }
        }
        let _ = self.connection.flush();
        programs
    }

    fn shown(
        &self,
        tag: &Tag,
        (programs, panes): (&mut BTreeMap<WindowId, String>, &mut Waits),
    ) -> Shown {
        let tag = match tag {
            Tag::Card(tag) => return drawing::card(tag, &self.texts),
            Tag::Field(text) => return Shown::Field(text.clone()),
            Tag::Toast(toast, layout) => return Shown::Toast(*toast, *layout),
            Tag::Window(tag) => tag,
        };
        let terminal = self.signs.is_a_terminal(&tag.app_id);
        let process = tag.process.filter(|_| terminal);
        let runs = process.map(|process| inside::runs(process, panes));
        let runs = runs.unwrap_or_default();
        let mut called: Vec<&str> = runs.iter().flatten().map(String::as_str).collect();
        called.dedup();
        if !called.is_empty() {
            programs.insert(tag.window, called.join(" "));
        }
        let app = App {
            app: &tag.app_id,
            title: &tag.title,
            runs: &runs,
        };
        Shown::Window {
            sign: self.signs.of(app, &self.icons),
            text: drawing::text(&self.faces, (&tag.app_id, &tag.title), tag.width),
            here: tag.here,
            lit: tag.lit,
        }
    }

    fn hangs(&self, sheet: &Sheet, picture: &Picture) -> Result<(), Errno> {
        let memory = memfd_create("bach-wm-label", MemfdFlags::CLOEXEC)?;
        let bytes = picture.bytes();
        written(&memory, &bytes)?;
        let size = i32::try_from(bytes.len()).map_err(|_| Errno::FBIG)?;
        sheet
            .life
            .while_it_lasts(|| self.pins(sheet, picture, &memory, size));
        Ok(())
    }

    fn pins(&self, sheet: &Sheet, picture: &Picture, memory: &OwnedFd, size: i32) {
        let [width, height] = [picture.pixels.width(), picture.pixels.height()].map(signed);
        let handle = &self.handle;
        let pool = self.shm.create_pool(memory.as_fd(), size, handle, ());
        let row = width.saturating_mul(4);
        let buffer = pool.create_buffer(0, width, height, row, Format::Argb8888, handle, ());
        pool.destroy();
        sheet.surface.attach(Some(&buffer), 0, 0);
        sheet.surface.damage_buffer(0, 0, width, height);
        if let Some(viewport) = &sheet.viewport {
            viewport.set_destination(signed(picture.width), signed(picture.height));
        }
        sheet.surface.commit();
    }
}

fn signed(side: u32) -> i32 {
    i32::try_from(side).unwrap_or(i32::MAX)
}

fn written(memory: &OwnedFd, mut bytes: &[u8]) -> Result<(), Errno> {
    while !bytes.is_empty() {
        match rustix::io::write(memory, bytes) {
            Ok(0) => return Err(Errno::IO),
            Ok(count) => bytes = bytes.get(count..).unwrap_or_default(),
            Err(Errno::INTR) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
