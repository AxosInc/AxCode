
use crate::client::BrowserHost;
use crate::cookies::ProfileEvent;
use crate::machine::EngineCaps;
use crate::protocol::{HostMsg, WireCookie};

impl BrowserHost {
    pub fn engine_cookies(&self) -> bool {
        matches!(self.caps, EngineCaps::Known { cookies: true, .. })
    }

    #[cfg(feature = "engine")]
    pub fn engine_profile_dir(&self) -> Option<std::path::PathBuf> {
        crate::profile::for_spawn(self.profile_dir.as_deref())
    }
    pub fn share_sign_ins(&self) -> bool {
        self.share_sign_ins
    }

    pub fn set_share_sign_ins(&mut self, enabled: bool) {
        self.share_sign_ins = enabled;
        if self.engine_cookies() {
            self.send(HostMsg::SetShareSignIns { enabled });
        }
    }

    pub fn request_profile_cookies(&mut self, partition: Option<String>) -> Option<u64> {
        if !self.engine_cookies() {
            return None;
        }
        let request_id = self.next_req_id;
        self.next_req_id += 1;
        self.send(HostMsg::ProfileCookiesList {
            request_id,
            partition,
        });
        Some(request_id)
    }

    pub fn import_profile_cookies(
        &mut self,
        partition: Option<String>,
        cookies: Vec<WireCookie>,
    ) -> Option<u64> {
        if !self.engine_cookies() {
            return None;
        }
        let request_id = self.next_req_id;
        self.next_req_id += 1;
        self.send(HostMsg::ProfileCookiesSet {
            request_id,
            partition,
            cookies,
        });
        Some(request_id)
    }

    pub fn delete_profile_cookie(
        &mut self,
        partition: Option<String>,
        url: String,
        name: String,
    ) -> Option<u64> {
        if !self.engine_cookies() {
            return None;
        }
        let request_id = self.next_req_id;
        self.next_req_id += 1;
        self.send(HostMsg::ProfileCookieDelete {
            request_id,
            partition,
            url,
            name,
        });
        Some(request_id)
    }

    pub fn probe_profile_cookies(&mut self) -> Option<u64> {
        if !self.engine_cookies() {
            return None;
        }
        let request_id = self.next_req_id;
        self.next_req_id += 1;
        self.send(HostMsg::ProfileProbeCookies { request_id });
        Some(request_id)
    }

    pub fn clear_profile_data(&mut self, sites: Vec<String>) -> Option<u64> {
        if !self.engine_cookies() {
            return None;
        }
        let request_id = self.next_req_id;
        self.next_req_id += 1;
        self.send(HostMsg::ClearProfileData { request_id, sites });
        Some(request_id)
    }

    pub fn sync_remote_cookies(&mut self, partition: String, from_remote: bool) -> Option<u64> {
        if !self.engine_cookies() || !self.share_sign_ins {
            return None;
        }
        let request_id = self.next_req_id;
        self.next_req_id += 1;
        self.send(HostMsg::SyncRemoteCookies {
            request_id,
            partition,
            from_remote,
        });
        Some(request_id)
    }

    pub fn take_profile_events_matching(&mut self, mut wanted: impl FnMut(&ProfileEvent) -> bool) -> Vec<ProfileEvent> {
        let (taken, kept): (Vec<_>, Vec<_>) = self.profile_events.drain(..).partition(|ev| wanted(ev));
        self.profile_events.extend(kept);
        taken
    }

    pub fn take_profile_events(&mut self) -> Vec<ProfileEvent> {
        self.profile_events.drain(..).collect()
    }
}