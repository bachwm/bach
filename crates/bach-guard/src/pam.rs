#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::mem::MaybeUninit;
use std::{ptr, slice};

use bach_secret::{Secret, wiped};
use rustix::io::Errno;

use crate::answer::TEXTS;

const SUCCESS: c_int = 0;
const BUFFER_ERROR: c_int = 5;
const PERMISSION_DENIED: c_int = 6;
const WRONG: c_int = 7;
const USER_UNKNOWN: c_int = 10;
const TOO_MANY_TRIES: c_int = 11;
const NEW_PASSWORD_NEEDED: c_int = 12;
const ACCOUNT_EXPIRED: c_int = 13;
const CONVERSATION_ERROR: c_int = 19;
const PASSWORD_EXPIRED: c_int = 27;
const HIDDEN_QUESTION: c_int = 1;
const OPEN_QUESTION: c_int = 2;
const ERROR_TEXT: c_int = 3;
const PLAIN_TEXT: c_int = 4;
const NO_EMPTY_PASSWORD: c_int = 0x0001;
const REFRESH: c_int = 0x0010;
const QUESTIONS_AT_ONCE: usize = 32;
const ACCOUNT_ROOM: usize = 1024;
const LARGEST_ACCOUNT: usize = 1024 * 1024;

#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}

#[repr(C)]
struct Reply {
    text: *mut c_char,
    code: c_int,
}

type Converses =
    unsafe extern "C" fn(c_int, *mut *const Message, *mut *mut Reply, *mut c_void) -> c_int;

#[repr(C)]
struct Conversation {
    converses: Converses,
    with: *mut c_void,
}

#[repr(C)]
struct Handle {
    _private: [u8; 0],
}

#[link(name = "libpam.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conversation: *const Conversation,
        handle: *mut *mut Handle,
    ) -> c_int;
    #[cfg(test)]
    fn pam_start_confdir(
        service: *const c_char,
        user: *const c_char,
        conversation: *const Conversation,
        folder: *const c_char,
        handle: *mut *mut Handle,
    ) -> c_int;
    fn pam_authenticate(handle: *mut Handle, flags: c_int) -> c_int;
    fn pam_acct_mgmt(handle: *mut Handle, flags: c_int) -> c_int;
    fn pam_setcred(handle: *mut Handle, flags: c_int) -> c_int;
    fn pam_strerror(handle: *mut Handle, code: c_int) -> *const c_char;
    fn pam_end(handle: *mut Handle, code: c_int) -> c_int;
}

#[repr(C)]
struct Account {
    name: *const c_char,
    password: *const c_char,
    user: u32,
    group: u32,
    about: *const c_char,
    home: *const c_char,
    shell: *const c_char,
}

unsafe extern "C" {
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
    fn getpwuid_r(
        user: u32,
        account: *mut Account,
        room: *mut c_char,
        size: usize,
        found: *mut *mut Account,
    ) -> c_int;
    fn getpwnam_r(
        name: *const c_char,
        account: *mut Account,
        room: *mut c_char,
        size: usize,
        found: *mut *mut Account,
    ) -> c_int;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    Yes,
    YesUnasked,
    No,
    Trouble(String),
}

struct Talk<'a> {
    password: Option<&'a Secret>,
    asked: bool,
    texts: usize,
    says: &'a mut dyn FnMut(&str),
}

pub fn name_of(user: u32) -> Option<CString> {
    let account =
        found(|account, room, size, found| unsafe { getpwuid_r(user, account, room, size, found) });
    account.map(|(name, _)| name)
}

pub fn number_of(name: &CStr) -> Option<u32> {
    let account = found(|account, room, size, found| unsafe {
        getpwnam_r(name.as_ptr(), account, room, size, found)
    });
    account.map(|(_, user)| user)
}

fn found(
    asks: impl Fn(*mut Account, *mut c_char, usize, *mut *mut Account) -> c_int,
) -> Option<(CString, u32)> {
    let mut size = ACCOUNT_ROOM;
    while size <= LARGEST_ACCOUNT {
        let mut room: Vec<c_char> = vec![0; size];
        let mut account = MaybeUninit::<Account>::uninit();
        let mut found = ptr::null_mut();
        let code = asks(
            account.as_mut_ptr(),
            room.as_mut_ptr(),
            room.len(),
            &raw mut found,
        );
        if code == Errno::RANGE.raw_os_error() {
            size *= 4;
            continue;
        }
        if code != 0 || found.is_null() {
            return None;
        }
        let (name, user) = unsafe { ((*found).name, (*found).user) };
        if name.is_null() {
            return None;
        }
        return Some((unsafe { CStr::from_ptr(name) }.to_owned(), user));
    }
    None
}

pub fn asks(service: &CStr, user: &CStr, password: &Secret, says: &mut dyn FnMut(&str)) -> Told {
    told_after(password, says, |conversation, handle| unsafe {
        pam_start(service.as_ptr(), user.as_ptr(), conversation, handle)
    })
}

fn told_after(
    password: &Secret,
    says: &mut dyn FnMut(&str),
    start: impl FnOnce(*const Conversation, *mut *mut Handle) -> c_int,
) -> Told {
    let mut talk = Talk {
        password: Some(password),
        asked: false,
        texts: 0,
        says,
    };
    let conversation = Conversation {
        converses,
        with: (&raw mut talk).cast(),
    };
    let handle = match started(&conversation, start) {
        Ok(handle) => handle,
        Err(why) => return Told::Trouble(why),
    };
    let code = unsafe { pam_authenticate(handle, NO_EMPTY_PASSWORD) };
    let told = match code {
        SUCCESS if talk.asked => Told::Yes,
        SUCCESS => Told::YesUnasked,
        PERMISSION_DENIED | WRONG | USER_UNKNOWN | TOO_MANY_TRIES | CONVERSATION_ERROR => Told::No,
        _ => Told::Trouble(in_words(handle, code)),
    };
    if told == Told::Yes {
        unsafe { pam_setcred(handle, REFRESH) };
    }
    unsafe { pam_end(handle, code) };
    told
}

#[derive(Debug, PartialEq, Eq)]
pub enum Entry {
    Open,
    OpenUnasked,
    Wrong,
    NeedsANewPassword,
    NotAllowed(String),
    Trouble(String),
}

pub trait Answers {
    fn hears(&mut self, text: &str);
    fn answers(&mut self, question: &str, is_hidden: bool) -> Option<Secret>;
}

struct Asking<'a> {
    person: &'a mut dyn Answers,
    asked: bool,
}

pub fn lets_in(service: &CStr, user: &CStr, person: &mut dyn Answers) -> Entry {
    entry_after(person, |conversation, handle| unsafe {
        pam_start(service.as_ptr(), user.as_ptr(), conversation, handle)
    })
}

fn entry_after(
    person: &mut dyn Answers,
    start: impl FnOnce(*const Conversation, *mut *mut Handle) -> c_int,
) -> Entry {
    let mut asking = Asking {
        person,
        asked: false,
    };
    let conversation = Conversation {
        converses: passes_on,
        with: (&raw mut asking).cast(),
    };
    let handle = match started(&conversation, start) {
        Ok(handle) => handle,
        Err(why) => return Entry::Trouble(why),
    };
    let mut code = unsafe { pam_authenticate(handle, 0) };
    let entry = match code {
        SUCCESS if asking.asked => {
            code = unsafe { pam_acct_mgmt(handle, 0) };
            match code {
                SUCCESS => Entry::Open,
                NEW_PASSWORD_NEEDED => Entry::NeedsANewPassword,
                PERMISSION_DENIED | WRONG | USER_UNKNOWN | ACCOUNT_EXPIRED | PASSWORD_EXPIRED => {
                    Entry::NotAllowed(in_words(handle, code))
                }
                _ => Entry::Trouble(in_words(handle, code)),
            }
        }
        SUCCESS => Entry::OpenUnasked,
        PERMISSION_DENIED | WRONG | USER_UNKNOWN | TOO_MANY_TRIES => Entry::Wrong,
        _ => Entry::Trouble(in_words(handle, code)),
    };
    unsafe { pam_end(handle, code) };
    entry
}

unsafe extern "C" fn passes_on(
    count: c_int,
    messages: *mut *const Message,
    replies: *mut *mut Reply,
    with: *mut c_void,
) -> c_int {
    let count = usize::try_from(count).unwrap_or(0);
    if !(1..=QUESTIONS_AT_ONCE).contains(&count)
        || messages.is_null()
        || replies.is_null()
        || with.is_null()
    {
        return CONVERSATION_ERROR;
    }
    let asking = unsafe { &mut *with.cast::<Asking<'_>>() };
    let given = unsafe { calloc(count, size_of::<Reply>()) }.cast::<Reply>();
    if given.is_null() {
        return BUFFER_ERROR;
    }
    for at in 0..count {
        let answered = unsafe { answered(asking, *messages.add(at)) };
        match answered {
            Ok(text) => unsafe { (*given.add(at)).text = text },
            Err(code) => {
                unsafe { forgets(given, at) };
                return code;
            }
        }
    }
    unsafe { *replies = given };
    SUCCESS
}

unsafe fn answered(asking: &mut Asking<'_>, message: *const Message) -> Result<*mut c_char, c_int> {
    if message.is_null() {
        return Err(CONVERSATION_ERROR);
    }
    let Message { style, text } = unsafe { ptr::read(message) };
    let text = if text.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(text) }
    };
    let text = text.to_string_lossy();
    match style {
        ERROR_TEXT | PLAIN_TEXT => {
            asking.person.hears(&text);
            Ok(ptr::null_mut())
        }
        HIDDEN_QUESTION | OPEN_QUESTION => {
            let answer = asking.person.answers(&text, style == HIDDEN_QUESTION);
            let answer = answer.ok_or(CONVERSATION_ERROR)?;
            asking.asked = true;
            unsafe { copied(&answer) }
        }
        _ => Err(CONVERSATION_ERROR),
    }
}

unsafe fn copied(answer: &Secret) -> Result<*mut c_char, c_int> {
    let bytes = answer.bytes();
    let copy = unsafe { calloc(bytes.len() + 1, 1) }.cast::<u8>();
    if copy.is_null() {
        return Err(BUFFER_ERROR);
    }
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), copy, bytes.len()) };
    Ok(copy.cast())
}

unsafe fn forgets(given: *mut Reply, count: usize) {
    for at in 0..count {
        let text = unsafe { (*given.add(at)).text };
        if !text.is_null() {
            let length = unsafe { CStr::from_ptr(text) }.count_bytes();
            wiped(unsafe { slice::from_raw_parts_mut(text.cast(), length) });
            unsafe { free(text.cast()) };
        }
    }
    unsafe { free(given.cast()) };
}

pub fn while_open<T>(service: &CStr, user: &CStr, looks: impl FnOnce() -> T) -> Result<T, String> {
    seen_while_open(looks, |conversation, handle| unsafe {
        pam_start(service.as_ptr(), user.as_ptr(), conversation, handle)
    })
}

fn seen_while_open<T>(
    looks: impl FnOnce() -> T,
    start: impl FnOnce(*const Conversation, *mut *mut Handle) -> c_int,
) -> Result<T, String> {
    let nobody = Conversation {
        converses,
        with: ptr::null_mut(),
    };
    let handle = started(&nobody, start)?;
    let seen = looks();
    unsafe { pam_end(handle, SUCCESS) };
    Ok(seen)
}

fn started(
    conversation: &Conversation,
    start: impl FnOnce(*const Conversation, *mut *mut Handle) -> c_int,
) -> Result<*mut Handle, String> {
    let mut handle = ptr::null_mut();
    let code = start(ptr::from_ref(conversation), &raw mut handle);
    if code != SUCCESS || handle.is_null() {
        return Err(in_words(handle, code));
    }
    Ok(handle)
}

fn in_words(handle: *mut Handle, code: c_int) -> String {
    let words = unsafe { pam_strerror(handle, code) };
    if words.is_null() {
        return format!("error {code}");
    }
    let words = unsafe { CStr::from_ptr(words) };
    words.to_string_lossy().into_owned()
}

unsafe extern "C" fn converses(
    count: c_int,
    messages: *mut *const Message,
    replies: *mut *mut Reply,
    with: *mut c_void,
) -> c_int {
    let count = usize::try_from(count).unwrap_or(0);
    if !(1..=QUESTIONS_AT_ONCE).contains(&count)
        || messages.is_null()
        || replies.is_null()
        || with.is_null()
    {
        return CONVERSATION_ERROR;
    }
    let talk = unsafe { &mut *with.cast::<Talk<'_>>() };
    let mut hidden = None;
    for at in 0..count {
        let message = unsafe { *messages.add(at) };
        if message.is_null() {
            return CONVERSATION_ERROR;
        }
        let Message { style, text } = unsafe { ptr::read(message) };
        match style {
            ERROR_TEXT | PLAIN_TEXT if text.is_null() => {}
            ERROR_TEXT | PLAIN_TEXT if talk.texts < TEXTS => {
                talk.texts += 1;
                (talk.says)(&unsafe { CStr::from_ptr(text) }.to_string_lossy());
            }
            ERROR_TEXT | PLAIN_TEXT => {}
            HIDDEN_QUESTION if hidden.is_none() && talk.password.is_some() => hidden = Some(at),
            _ => return CONVERSATION_ERROR,
        }
    }
    let given = unsafe { calloc(count, size_of::<Reply>()) }.cast::<Reply>();
    if given.is_null() {
        return BUFFER_ERROR;
    }
    if let Some(at) = hidden
        && let Some(password) = talk.password.take()
    {
        let password = password.bytes();
        let copy = unsafe { calloc(password.len() + 1, 1) }.cast::<u8>();
        if copy.is_null() {
            unsafe { free(given.cast()) };
            return BUFFER_ERROR;
        }
        unsafe {
            ptr::copy_nonoverlapping(password.as_ptr(), copy, password.len());
            (*given.add(at)).text = copy.cast();
        }
        talk.asked = true;
    }
    unsafe { *replies = given };
    SUCCESS
}

#[cfg(test)]
pub fn while_open_in<T>(
    folder: &CStr,
    service: &CStr,
    looks: impl FnOnce() -> T,
) -> Result<T, String> {
    let user = c"somebody";
    seen_while_open(looks, |conversation, handle| unsafe {
        pam_start_confdir(
            service.as_ptr(),
            user.as_ptr(),
            conversation,
            folder.as_ptr(),
            handle,
        )
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::thread::scope;

    use super::*;
    use crate::tests::Folder;

    const SERVICE: &str = "bach-test";
    const OURS: &str = include_str!("../../../share/pam.d/bach-lock");

    fn secret(password: &str) -> Secret {
        let mut secret = Secret::empty();
        assert!(password.chars().all(|letter| secret.takes(letter)));
        secret
    }

    fn asks_in(folder: &Folder, password: &str) -> (Told, Vec<String>) {
        let [service, user, confined] = [
            SERVICE,
            "somebody",
            folder.path().to_str().expect("a path that is text"),
        ]
        .map(|text| CString::new(text).expect("no zero byte"));
        let mut said = Vec::new();
        let told = told_after(
            &secret(password),
            &mut |text| said.push(text.to_string()),
            |conversation, handle| unsafe {
                pam_start_confdir(
                    service.as_ptr(),
                    user.as_ptr(),
                    conversation,
                    confined.as_ptr(),
                    handle,
                )
            },
        );
        (told, said)
    }

    fn told_by(lines: &str, password: &str) -> Told {
        let folder = Folder::new();
        fs::write(folder.path().join(SERVICE), lines).expect("a service file");
        asks_in(&folder, password).0
    }

    fn argument(before: &str, path: &Path) -> String {
        let path = path.to_str().expect("a path that is text");
        format!("[{before}{}]", path.replace(']', "\\]"))
    }

    fn a_text(folder: &Folder) -> String {
        let path = folder.path().join("text");
        fs::write(&path, "Bring your badge\n").expect("a text");
        format!("auth optional pam_echo.so {}\n", argument("file=", &path))
    }

    fn with_a_script(folder: &Folder, before: &str, script: &str) {
        let path = folder.path().join("script");
        fs::write(&path, script).expect("a script");
        let lines = format!(
            "{before}auth [success=done default=ignore] pam_exec.so quiet expose_authtok /bin/sh {}\nauth required pam_deny.so\n",
            argument("", &path)
        );
        fs::write(folder.path().join(SERVICE), lines).expect("a service file");
    }

    #[test]
    fn the_right_password_is_a_yes_and_a_wrong_one_is_a_no() {
        let folder = Folder::new();
        with_a_script(
            &folder,
            "",
            "[ \"$(tr -d '\\0')\" = 'grüne Wiese 7' ] && [ \"$PAM_USER\" = somebody ]",
        );

        assert_eq!(asks_in(&folder, "grüne Wiese 7").0, Told::Yes);
        for wrong in ["grüne Wiese", "grüne Wiese 77", "Grüne Wiese 7", " "] {
            assert_eq!(asks_in(&folder, wrong).0, Told::No, "{wrong:?}");
        }
    }

    #[test]
    fn a_notice_before_the_question_leaves_the_password_for_the_question() {
        let folder = Folder::new();
        let notice = a_text(&folder);
        with_a_script(&folder, &notice, "[ \"$(tr -d '\\0')\" = word ]");

        let (told, said) = asks_in(&folder, "word");

        assert_eq!(told, Told::Yes);
        assert_eq!(said.len(), 1);
        assert_eq!(asks_in(&folder, "wort").0, Told::No);
    }

    #[test]
    fn a_yes_without_a_question_is_told_apart() {
        assert_eq!(
            told_by("auth required pam_permit.so\n", "any"),
            Told::YesUnasked
        );
    }

    #[test]
    fn a_refusal_a_missing_module_and_a_missing_file_are_no_yes() {
        assert_eq!(told_by("auth required pam_deny.so\n", "any"), Told::No);
        for lines in [
            "auth required pam_that_is_not_there.so\n",
            "auth nonsense\n",
        ] {
            let told = told_by(lines, "any");
            assert!(
                matches!(told, Told::Trouble(_) | Told::No),
                "{lines:?}: {told:?}"
            );
        }
        assert!(matches!(asks_in(&Folder::new(), "any").0, Told::Trouble(_)));
    }

    #[test]
    fn what_the_modules_say_is_told_at_most_eight_times() {
        let folder = Folder::new();
        let lines = format!("{}auth required pam_deny.so\n", a_text(&folder).repeat(12));
        fs::write(folder.path().join(SERVICE), lines).expect("a service file");

        let (told, said) = asks_in(&folder, "any");

        assert_eq!(told, Told::No);
        assert_eq!(said.len(), TEXTS);
        assert!(said.iter().all(|text| text.contains("Bring your badge")));
    }

    #[test]
    fn our_service_file_opens_only_when_every_module_it_needs_says_success() {
        let answers = [
            "success",
            "ignore",
            "user_unknown",
            "try_again",
            "new_authtok_reqd",
        ];
        let modules = ["preauth", "pam_unix.so", "authfail", "authsucc"];
        let debugged = |line: &str, answer: &str| {
            let (control, module) = line.split_once("pam_").expect("a line with a module");
            assert!(!module.contains(']'), "{line}");
            format!("{control}pam_debug.so auth={answer}\n")
        };
        let lines: Vec<&str> = OURS
            .lines()
            .filter(|line| line.starts_with("auth"))
            .collect();
        assert_eq!(lines.len(), 5);
        assert!(lines[4].contains("pam_deny.so"), "{}", lines[4]);
        for (line, module) in lines.iter().zip(modules) {
            assert!(line.contains(module), "{line} is not the line of {module}");
        }

        for turn in 0..answers.len().pow(4) {
            let picked: Vec<&str> = (0..4)
                .map(|at| answers[turn / answers.len().pow(at) % answers.len()])
                .collect();
            let mut text: String = lines
                .iter()
                .zip(&picked)
                .map(|(line, answer)| debugged(line, answer))
                .collect();
            text.push_str(lines[4]);
            text.push('\n');

            let opens = !matches!(told_by(&text, "any"), Told::No | Told::Trouble(_));

            let needed = [0, 1, 3].iter().all(|at| picked[*at] == "success");
            assert_eq!(opens, needed, "{picked:?}");
        }
    }

    fn converse(talk: &mut Talk<'_>, styles: &[c_int]) -> (c_int, Vec<Option<Vec<u8>>>) {
        conversed(converses, (&raw mut *talk).cast(), styles)
    }

    fn conversed(
        converses: Converses,
        with: *mut c_void,
        styles: &[c_int],
    ) -> (c_int, Vec<Option<Vec<u8>>>) {
        let text = CString::new("text").expect("no zero byte");
        let messages: Vec<Message> = styles
            .iter()
            .map(|style| Message {
                style: *style,
                text: text.as_ptr(),
            })
            .collect();
        let mut pointers: Vec<*const Message> = messages.iter().map(ptr::from_ref).collect();
        let mut replies = ptr::null_mut();
        let code = unsafe {
            converses(
                c_int::try_from(styles.len()).expect("few messages"),
                pointers.as_mut_ptr(),
                &raw mut replies,
                with,
            )
        };
        if replies.is_null() {
            return (code, Vec::new());
        }
        let given = (0..styles.len())
            .map(|at| {
                let text = unsafe { (*replies.add(at)).text };
                (!text.is_null()).then(|| {
                    let bytes = unsafe { CStr::from_ptr(text) }.to_bytes().to_vec();
                    unsafe { free(text.cast()) };
                    bytes
                })
            })
            .collect();
        unsafe { free(replies.cast()) };
        (code, given)
    }

    #[test]
    fn only_the_first_hidden_question_gets_the_password() {
        let password = secret("word");
        let mut says = |_: &str| {};
        let mut talk = Talk {
            password: Some(&password),
            asked: false,
            texts: 0,
            says: &mut says,
        };

        for refused in [
            &[][..],
            &[OPEN_QUESTION],
            &[HIDDEN_QUESTION, HIDDEN_QUESTION],
            &[HIDDEN_QUESTION, OPEN_QUESTION],
            &[7],
            &[PLAIN_TEXT; QUESTIONS_AT_ONCE + 1],
        ] {
            assert_eq!(
                converse(&mut talk, refused),
                (CONVERSATION_ERROR, Vec::new())
            );
        }
        for notice in [&[PLAIN_TEXT][..], &[ERROR_TEXT, PLAIN_TEXT]] {
            assert_eq!(
                converse(&mut talk, notice),
                (SUCCESS, vec![None; notice.len()])
            );
        }
        assert!(!talk.asked);
        assert_eq!(
            converse(&mut talk, &[PLAIN_TEXT, HIDDEN_QUESTION, ERROR_TEXT]),
            (SUCCESS, vec![None, Some(b"word".to_vec()), None])
        );
        assert!(talk.asked);
        assert_eq!(
            converse(&mut talk, &[HIDDEN_QUESTION]),
            (CONVERSATION_ERROR, Vec::new())
        );
    }

    #[derive(Default)]
    struct Answering {
        answers: Vec<&'static str>,
        heard: Vec<String>,
        asked: Vec<(String, bool)>,
    }

    impl Answers for Answering {
        fn hears(&mut self, text: &str) {
            self.heard.push(text.to_string());
        }

        fn answers(&mut self, question: &str, is_hidden: bool) -> Option<Secret> {
            self.asked.push((question.to_string(), is_hidden));
            let more = !self.answers.is_empty();
            more.then(|| secret(self.answers.remove(0)))
        }
    }

    fn enters(folder: &Folder, person: &mut Answering) -> Entry {
        let service = CString::new(SERVICE).expect("no zero byte");
        let confined = folder.path().to_str().expect("a path that is text");
        let confined = CString::new(confined).expect("no zero byte");
        entry_after(person, |conversation, handle| unsafe {
            pam_start_confdir(
                service.as_ptr(),
                c"somebody".as_ptr(),
                conversation,
                confined.as_ptr(),
                handle,
            )
        })
    }

    fn account(folder: &Folder, line: &str) {
        let service = folder.path().join(SERVICE);
        let before = fs::read_to_string(&service).expect("a service file");
        let lines: String = before
            .lines()
            .filter(|before| !before.starts_with("account"))
            .map(|before| format!("{before}\n"))
            .collect();
        fs::write(service, format!("{lines}account {line}\n")).expect("a service file");
    }

    #[test]
    fn a_login_needs_the_password_and_the_rules_of_the_account() {
        let folder = Folder::new();
        let notice = a_text(&folder);
        with_a_script(&folder, &notice, "[ \"$(tr -d '\\0')\" = word ]");
        let tried = |answer: &'static str| {
            let mut person = Answering {
                answers: vec![answer],
                ..Answering::default()
            };
            let entry = enters(&folder, &mut person);
            assert_eq!(person.asked.len(), 1);
            assert!(person.asked[0].1);
            assert!(person.heard[0].contains("Bring your badge"));
            entry
        };

        account(&folder, "required pam_permit.so");
        assert_eq!(tried("word"), Entry::Open);
        assert_eq!(tried("wort"), Entry::Wrong);

        for (line, entry) in [
            (
                "required pam_debug.so acct=new_authtok_reqd",
                Entry::NeedsANewPassword,
            ),
            (
                "required pam_debug.so acct=acct_expired",
                Entry::NotAllowed(String::new()),
            ),
            (
                "required pam_debug.so acct=perm_denied",
                Entry::NotAllowed(String::new()),
            ),
            (
                "required pam_debug.so acct=authtok_expired",
                Entry::NotAllowed(String::new()),
            ),
            ("required pam_deny.so", Entry::NotAllowed(String::new())),
            (
                "required pam_debug.so acct=system_err",
                Entry::Trouble(String::new()),
            ),
            (
                "required pam_debug.so acct=authinfo_unavail",
                Entry::Trouble(String::new()),
            ),
        ] {
            account(&folder, line);
            match (tried("word"), entry) {
                (Entry::NotAllowed(why), Entry::NotAllowed(_))
                | (Entry::Trouble(why), Entry::Trouble(_)) => assert!(!why.is_empty()),
                (told, wanted) => assert_eq!(told, wanted, "{line}"),
            }
            assert_eq!(tried("wort"), Entry::Wrong, "{line}");
            assert_eq!(asks_in(&folder, "word").0, Told::Yes, "the lock at {line}");
        }
    }

    #[test]
    fn a_login_that_nobody_answers_or_that_asks_nothing_is_no_yes() {
        let folder = Folder::new();
        with_a_script(&folder, "", "true");
        account(&folder, "required pam_permit.so");
        assert_eq!(enters(&folder, &mut Answering::default()), Entry::Wrong);

        let lines = "auth required pam_permit.so\naccount required pam_permit.so\n";
        fs::write(folder.path().join(SERVICE), lines).expect("a service file");
        assert_eq!(
            enters(&folder, &mut Answering::default()),
            Entry::OpenUnasked
        );

        let nothing = Folder::new();
        let entry = enters(&nothing, &mut Answering::default());
        assert!(matches!(entry, Entry::Trouble(_)), "{entry:?}");
    }

    #[test]
    fn a_conversation_that_failed_is_no_wrong_password() {
        let folder = Folder::new();
        let entry = |answer: &str| {
            let line = format!("auth required pam_debug.so auth={answer}\n");
            fs::write(folder.path().join(SERVICE), line).expect("a service file");
            enters(&folder, &mut Answering::default())
        };
        assert_eq!(entry("auth_err"), Entry::Wrong);
        for trouble in ["conv_err", "system_err"] {
            let told = entry(trouble);
            assert!(matches!(told, Entry::Trouble(_)), "{trouble}: {told:?}");
        }
    }

    fn passed_on(person: &mut Answering, styles: &[c_int]) -> (c_int, Vec<Option<Vec<u8>>>) {
        let mut asking = Asking {
            person,
            asked: false,
        };
        conversed(passes_on, (&raw mut asking).cast(), styles)
    }

    #[test]
    fn every_question_of_a_login_is_passed_on_and_no_answer_ends_it() {
        let answers = vec!["word", "", "77"];
        let mut person = Answering {
            answers,
            ..Answering::default()
        };
        let styles = [PLAIN_TEXT, HIDDEN_QUESTION, OPEN_QUESTION, ERROR_TEXT];
        assert_eq!(
            passed_on(&mut person, &styles),
            (
                SUCCESS,
                vec![None, Some(b"word".to_vec()), Some(Vec::new()), None]
            )
        );
        let hidden: Vec<bool> = person.asked.iter().map(|(_, hidden)| *hidden).collect();
        assert_eq!((hidden, person.heard.len()), (vec![true, false], 2));
        for refused in [
            &[][..],
            &[7],
            &[HIDDEN_QUESTION, HIDDEN_QUESTION],
            &[PLAIN_TEXT; QUESTIONS_AT_ONCE + 1],
        ] {
            let told = passed_on(&mut person, refused);
            assert_eq!(told, (CONVERSATION_ERROR, Vec::new()), "{refused:?}");
        }
    }

    #[test]
    fn a_user_without_an_account_has_no_name() {
        assert_eq!(name_of(0).as_deref(), Some(c"root"));
        assert_eq!(name_of(4_000_000_123), None);
        assert_eq!(number_of(c"root"), Some(0));
        assert_eq!(number_of(c"nobody there"), None);
        assert_eq!(number_of(c"root"), Some(0));
        assert_eq!(number_of(c"nobody by this name"), None);
    }

    #[test]
    fn accounts_asked_for_at_once_are_not_mixed_up() {
        let list = fs::read("/etc/passwd").unwrap_or_default();
        let names = list.split(|byte| *byte == b'\n');
        let names = names.filter_map(|line| line.split(|byte| *byte == b':').next());
        let there = names.filter_map(|name| {
            let name = CString::new(name).ok()?;
            let user = number_of(&name)?;
            (name_of(user)? == name).then_some((name, user))
        });
        let nobody = 4_000_000_123;
        let missing = (c"nobody there".to_owned(), nobody);
        let root = (c"root".to_owned(), 0);
        let accounts = there.filter(|account| *account != root).take(3);
        let mut accounts: Vec<_> = accounts.collect();
        accounts.extend([missing, root]);
        scope(|threads| {
            for (name, user) in &accounts {
                let is_there = *user != nobody;
                threads.spawn(move || {
                    for _ in 0..200 {
                        assert_eq!(number_of(name), is_there.then_some(*user));
                        assert_eq!(name_of(*user).as_ref(), is_there.then_some(name));
                    }
                });
            }
        });
    }

    #[test]
    fn an_account_that_needs_more_room_is_asked_for_again() {
        let needs = |room| {
            found(|account, start, size, found| {
                if size < room {
                    return Errno::RANGE.raw_os_error();
                }
                unsafe { getpwuid_r(0, account, start, size, found) }
            })
        };
        let root = Some((c"root".to_owned(), 0));
        assert_eq!(needs(ACCOUNT_ROOM + 1), root);
        assert_eq!(needs(LARGEST_ACCOUNT), root);
        assert_eq!(needs(LARGEST_ACCOUNT + 1), None);
    }
}
