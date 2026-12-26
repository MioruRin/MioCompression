use super::{
    workspace::{clear_pw, preset, switch_format},
    App, Format,
};
use mio_services::options::methods;
pub(super) use mio_services::options::Limits;
impl App {
    pub(super) fn limits(&self) -> Limits {
        self.opt.limits(self.sys.hw.logical, self.sys.hw.physical)
    }
    pub(super) fn profile_hint(&self) -> (Option<usize>, bool) {
        self.opt.profile_hint(self.list())
    }
    pub(super) fn choose_profile(&mut self, f: Format, chosen: Option<usize>) {
        if f != self.opt.format {
            if methods(f).is_none()
                && (self.desk.encrypt
                    || !self.pw.comp_pw.is_empty()
                    || !self.pw.comp_pw2.is_empty())
            {
                self.work.pending = Some(f);
            } else {
                switch_format(self, f);
            }
        } else if let Some(i) = chosen.filter(|i| *i < 3) {
            preset(self, i);
        }
    }
    pub(super) fn confirm_format(&mut self, accept: bool) {
        if let Some(next) = self.work.pending.take() {
            if accept {
                clear_pw(self);
                switch_format(self, next);
            }
        }
    }
    pub(super) fn encryption(&self) -> Option<bool> {
        self.opt.method_choices().map(|_| {
            self.desk.encrypt
                || !self.pw.comp_pw.is_empty()
                || !self.pw.comp_pw2.is_empty()
                || (self.opt.format == Format::SevenZ && self.opt.head_encrypt)
        })
    }
    pub(super) fn set_encryption(&mut self, en: bool) {
        if !en {
            clear_pw(self);
        }
        self.desk.encrypt = en;
    }
    pub(super) fn needs_container(&self) -> bool {
        self.opt.format == Format::Raw && (self.list().len() > 1 || self.first_input_is_folder())
    }
}
