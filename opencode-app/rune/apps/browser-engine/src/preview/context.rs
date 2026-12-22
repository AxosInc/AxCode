
use std::sync::Arc;

use browser_policy::preview::{
    is_preview_scheme, preview_initiator_allowed, preview_subresource_allowed,
};
use cef::rc::Rc as _;
use cef::{
    Browser, Callback, CefString, Frame, ImplFrame, ImplRequest, ImplRequestContext,
    ImplResourceRequestHandler, Request, ResourceRequestHandler, Response, ReturnValue,
    WrapResourceRequestHandler, wrap_resource_request_handler,
};

use super::handler::PreviewSchemeHandlerFactory;
use super::{PreviewGrant, PreviewRegistry, scheme};
use crate::context::ContextHooks;
use crate::output::Output;

pub fn preview_context_hooks(
    grant: Arc<PreviewGrant>,
    registry: Arc<PreviewRegistry>,
    out_tx: Output,
) -> ContextHooks {
    let filter_grant = grant.clone();
    let factory_grant = grant;
    ContextHooks {
        resource_filter: Some(Arc::new(move |_browser, frame, request, is_navigation, _is_download, initiator, _disable| {
            handle_resource_request(&filter_grant, frame, request, is_navigation, initiator)
        })),
        exclude_default_cookie_schemes: true,
        require_lockdown_prefs: true,
        on_initialized: Some(Box::new(move |ctx| {
            factory_grant.mark_ready();
            let mut factory = PreviewSchemeHandlerFactory::new(factory_grant.clone(), registry, out_tx);
            let _ = ctx.register_scheme_handler_factory(
                Some(&CefString::from(scheme::PREVIEW_SCHEME)),
                Some(&CefString::from(factory_grant.grant_host.as_str())),
                Some(&mut factory),
            );
        })),
    }
}

pub fn handle_resource_request(
    grant: &Arc<PreviewGrant>,
    frame: Option<&mut Frame>,
    request: Option<&mut Request>,
    is_navigation: i32,
    request_initiator: Option<&CefString>,
) -> Option<ResourceRequestHandler> {
    let initiator = request_initiator.map(CefString::to_string);
    let trimmed = initiator.as_deref().map(str::trim);
    let is_main_nav = is_navigation != 0 && frame.is_some_and(|f| f.is_main() == 1);
    let browser_initiated = is_main_nav && matches!(trimmed, None | Some("") | Some("null"));
    let initiator_ok =
        grant.is_ready() && (browser_initiated || preview_initiator_allowed(trimmed, &grant.grant_host));
    if let Some(req) = request {
        let req_id = req.identifier();
        let url = CefString::from(&req.url()).to_string();
        if req_id != 0
            && grant.is_ready()
            && is_preview_scheme(&url)
            && preview_subresource_allowed(&url, &grant.grant_host)
            && initiator_ok
        {
            grant.record_initiator(req_id, browser_initiated, true);
        }
    }
    Some(PreviewResourceFilter::new(grant.clone(), initiator_ok))
}

wrap_resource_request_handler! {
    pub struct PreviewResourceFilter {
        grant: Arc<PreviewGrant>,
        initiator_ok: bool,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            if self.grant.is_revoked() {
                return ReturnValue::CANCEL;
            }
            let Some(req) = request else {
                return ReturnValue::CANCEL;
            };
            let url = CefString::from(&req.url()).to_string();
            if !self.grant.is_ready() {
                return if url.trim().eq_ignore_ascii_case("about:blank") {
                    ReturnValue::CONTINUE
                } else {
                    ReturnValue::CANCEL
                };
            }
            if !preview_subresource_allowed(&url, &self.grant.grant_host) {
                return ReturnValue::CANCEL;
            }
            if is_preview_scheme(&url) && (!self.initiator_ok || req.identifier() == 0) {
                return ReturnValue::CANCEL;
            }
            ReturnValue::CONTINUE
        }

        fn on_resource_redirect(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _response: Option<&mut Response>,
            new_url: Option<&mut CefString>,
        ) {
            let Some(new_url) = new_url else { return };
            let target = new_url.to_string();
            if self.grant.is_revoked() || !preview_subresource_allowed(&target, &self.grant.grant_host) {
                *new_url = CefString::from("");
            }
        }

        fn on_protocol_execution(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            allow_os_execution: Option<&mut ::std::os::raw::c_int>,
        ) {
            if let Some(allow) = allow_os_execution {
                *allow = 0;
            }
        }
    }
}