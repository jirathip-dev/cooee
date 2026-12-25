use cooee_ffi::FfiError;
use cooee_proto::{FileKind, SentFile};
use cooee_viewer::Viewer;
use gpui::Context;

use crate::app::Desk;
use crate::features::files::ready::{Ready, folder, ready};

pub(crate) struct OpenFile {
    pub(crate) file: SentFile,
    pub(crate) from: String,
    pub(crate) ready: Option<Ready>,
    pub(crate) viewer: Option<Viewer>,
    pub(crate) problem: Option<String>,
    newest: bool,
}

#[derive(Default)]
pub(crate) struct FilesPane {
    pub(crate) open: Option<OpenFile>,
}

impl FilesPane {
    pub(crate) fn shows(&self, file: &SentFile) -> bool {
        self.open.as_ref().is_some_and(|o| o.file.name == file.name)
    }

    pub(crate) fn clicked(&self) -> Vec<String> {
        let viewer = self.open.as_ref().and_then(|o| o.viewer.as_ref());
        viewer.map_or_else(Vec::new, Viewer::clicked)
    }
}

impl Desk {
    pub(crate) fn open_file(&mut self, file: SentFile, cx: &mut Context<Self>) {
        let Some(chat) = &self.chat.open else {
            return;
        };
        if self.files.shows(&file) {
            return;
        }
        let newest = chat.newest_file(&file);
        let from = newest.as_ref().map_or("you", |_| chat.name.as_str());
        let thread = chat.thread.clone();
        let before = self.files.open.take();
        self.portrait.profile = false;
        self.files.open = Some(OpenFile {
            newest: newest.is_some_and(|n| n.name == file.name),
            from: file.from(from),
            file: file.clone(),
            ready: None,
            viewer: before
                .filter(|b| b.file.title == file.title)
                .and_then(|b| b.viewer),
            problem: None,
        });
        let work = cx.background_executor().clone();
        let name = file.name.clone();
        self.call_handled(
            cx,
            async move |c| {
                let bytes = c.file(thread, file.name.clone()).await?;
                let made = work.spawn(async move { ready(&folder(), &file, &bytes) });
                made.await
                    .map_err(|e| FfiError::Local { why: e.to_string() })
            },
            {
                let name = name.clone();
                move |desk, ready, _| {
                    if let Some(open) = desk.files.open.as_mut().filter(|o| o.file.name == name) {
                        open.viewer = None;
                        open.ready = Some(ready);
                    }
                }
            },
            move |desk, e, _| {
                if let Some(open) = desk.files.open.as_mut().filter(|o| o.file.name == name) {
                    open.problem = Some(e.to_string());
                }
            },
        );
    }

    pub(crate) fn follow_file(&mut self, cx: &mut Context<Self>) {
        let open = self.files.open.as_ref();
        let open = open.filter(|o| o.newest && o.file.kind() == FileKind::Page);
        let next = open.and_then(|o| self.chat.open.as_ref()?.newest_file(&o.file));
        if let Some(next) = next {
            self.open_file(next, cx);
        }
    }
}
