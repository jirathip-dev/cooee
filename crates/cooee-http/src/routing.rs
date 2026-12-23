use std::{pin::Pin, sync::Arc};

use axum::{
    extract::Request,
    handler::Handler,
    response::Response,
    routing::{self, MethodRouter},
};

type Reply = Pin<Box<dyn Future<Output = Response> + Send>>;

struct Erased<S>(Arc<dyn Fn(Request, S) -> Reply + Send + Sync>);

impl<S> Clone for Erased<S> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<S: 'static> Handler<Self, S> for Erased<S> {
    type Future = Reply;

    fn call(self, req: Request, state: S) -> Reply {
        (self.0)(req, state)
    }
}

fn erased<T, S, H: Handler<T, S>>(handler: H) -> Erased<S> {
    Erased(Arc::new(move |req, state| {
        Box::pin(handler.clone().call(req, state))
    }))
}

macro_rules! methods {
    ($($method:ident),*) => {$(
        #[doc = concat!("`axum::routing::", stringify!($method), "` of `handler`, erased.")]
        pub(crate) fn $method<T, S, H>(handler: H) -> MethodRouter<S>
        where
            T: 'static,
            S: Clone + Send + Sync + 'static,
            H: Handler<T, S>,
        {
            routing::$method(erased(handler))
        }
    )*};
}

methods!(delete, get, post, put);
