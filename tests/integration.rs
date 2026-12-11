//! End-to-end frame-level integration tests driven with `cpui::Offscreen` and `cpui::Context`.

use std::sync::{Arc, Mutex};

use cpui::{App, Context, Offscreen, Rect, Style, Theme, Ui};
use cpui_router::prelude::*;

fn offscreen() -> (Offscreen, Context) {
    let target = Offscreen::new(640.0, 480.0, 1.0).expect("offscreen target");
    let ctx = Context::new(Theme::light());
    (target, ctx)
}

fn click_rect<A: App>(target: &mut Offscreen, ctx: &mut Context, app: &mut A, rect: Rect) {
    assert!(
        rect.w > 0.0 && rect.h > 0.0,
        "cannot click an unlaid-out rect: {rect:?}"
    );
    let center = (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
    ctx.input.pointer = Some(center);
    ctx.frame(target, app);
    ctx.input.pressed = true;
    ctx.frame(target, app);
    ctx.input.released = true;
    ctx.frame(target, app);
}

#[test]
fn click_link_and_nav_link_navigates_and_updates_active_state() {
    struct TestApp {
        router: Router,
        home_rect: Rect,
        about_rect: Rect,
        home_active: bool,
        about_active: bool,
        rendered: String,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let router = self.router.clone();
            router.scope(ui, |ui| {
                ui.column().p(12).gap(8).children(|ui| {
                    ui.row().gap(8).children(|ui| {
                        let home_nav = NavLink::new("/", "Home");
                        self.home_active = home_nav.is_active(ui);
                        self.home_rect = home_nav.show(ui).rect();

                        let about_nav = NavLink::new("/about", "About");
                        self.about_active = about_nav.is_active(ui);
                        self.about_rect = about_nav.show(ui).rect();
                    });

                    Routes::new()
                        .child(Route::new().index().render(|app: &mut TestApp, ui| {
                            app.rendered = String::from("home");
                            ui.heading("Home Page");
                        }))
                        .child(Route::new().path("about").render(|app: &mut TestApp, ui| {
                            app.rendered = String::from("about");
                            ui.heading("About Page");
                        }))
                        .show_with(ui, self);
                });
            });
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::new(),
        home_rect: Rect::default(),
        about_rect: Rect::default(),
        home_active: false,
        about_active: false,
        rendered: String::new(),
    };

    ctx.frame(&mut target, &mut app);
    assert_eq!(app.rendered, "home");
    assert!(app.home_active);
    assert!(!app.about_active);

    let about_rect = app.about_rect;
    click_rect(&mut target, &mut ctx, &mut app, about_rect);

    assert_eq!(app.router.pathname(), "/about");
    assert_eq!(app.router.navigation_type(), NavigationType::Push);
    assert_eq!(app.rendered, "about");
    assert!(!app.home_active);
    assert!(app.about_active);
}

#[test]
fn link_push_vs_replace_and_history_navigation() {
    struct TestApp {
        router: Router,
        push_rect: Rect,
        replace_rect: Rect,
        nav_type: NavigationType,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let router = self.router.clone();
            router.scope(ui, |ui| {
                self.nav_type = use_navigation_type(ui);
                ui.row().p(12).gap(8).children(|ui| {
                    self.push_rect = Link::new("/step1", "Push").show(ui).rect();
                    self.replace_rect = Link::new("/step2", "Replace")
                        .replace(true)
                        .state([("from", "step1")])
                        .show(ui)
                        .rect();
                });
            });
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::new(),
        push_rect: Rect::default(),
        replace_rect: Rect::default(),
        nav_type: NavigationType::Pop,
    };

    ctx.frame(&mut target, &mut app);
    assert_eq!(app.router.history_len(), 1);
    assert_eq!(app.nav_type, NavigationType::Pop);

    let push_rect = app.push_rect;
    click_rect(&mut target, &mut ctx, &mut app, push_rect);
    assert_eq!(app.router.pathname(), "/step1");
    assert_eq!(app.router.history_len(), 2);
    assert_eq!(app.nav_type, NavigationType::Push);

    let replace_rect = app.replace_rect;
    click_rect(&mut target, &mut ctx, &mut app, replace_rect);
    assert_eq!(app.router.pathname(), "/step2");
    assert_eq!(app.router.history_len(), 2, "replace reuses history entry");
    assert_eq!(app.nav_type, NavigationType::Replace);
    assert_eq!(app.router.location().state_get("from"), Some("step1"));

    assert!(app.router.back());
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.router.pathname(), "/");
    assert_eq!(app.nav_type, NavigationType::Pop);

    assert!(app.router.forward());
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.router.pathname(), "/step2");
    assert_eq!(app.router.location().state_get("from"), Some("step1"));
    assert_eq!(app.nav_type, NavigationType::Pop);
}

#[test]
fn layout_relative_links_before_and_after_outlet_resolve_against_layout_route() {
    struct TestApp {
        router: Router,
        before_outlet_rect: Rect,
        after_outlet_rect: Rect,
        child_up_rect: Rect,
        child_path_rel_rect: Rect,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let router = self.router.clone();
            router.scope(ui, |ui| {
                Routes::new()
                    .child(
                        Route::new()
                            .path("/")
                            .render(|app: &mut TestApp, ui| {
                                ui.column().p(12).gap(8).children(|ui| {
                                    outlet_with(ui, app);
                                });
                            })
                            .child(
                                Route::new()
                                    .path("settings")
                                    .render(|app: &mut TestApp, ui| {
                                        // Relative link BEFORE outlet must resolve against `/settings`.
                                        app.before_outlet_rect =
                                            Link::new("security", "Security").show(ui).rect();

                                        outlet_with(ui, app);

                                        // Relative link AFTER outlet must STILL resolve against `/settings`.
                                        app.after_outlet_rect =
                                            Link::new("billing", "Billing").show(ui).rect();
                                    })
                                    .children([
                                        Route::new().path("profile").render(
                                            |app: &mut TestApp, ui| {
                                                // `..` climbs from `/settings/profile` to `/settings`.
                                                app.child_up_rect =
                                                    Link::new("..", "Up").show(ui).rect();
                                                // Path-relative climbs one path segment.
                                                app.child_path_rel_rect =
                                                    Link::new("../other", "Sibling")
                                                        .relative(Relative::Path)
                                                        .show(ui)
                                                        .rect();
                                            },
                                        ),
                                        Route::new().path("security").element(|ui| {
                                            ui.text("Security");
                                        }),
                                        Route::new().path("billing").element(|ui| {
                                            ui.text("Billing");
                                        }),
                                    ]),
                            ),
                    )
                    .show_with(ui, self);
            });
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::at("/settings/profile"),
        before_outlet_rect: Rect::default(),
        after_outlet_rect: Rect::default(),
        child_up_rect: Rect::default(),
        child_path_rel_rect: Rect::default(),
    };

    ctx.frame(&mut target, &mut app);

    // Click relative link before outlet -> `/settings/security` (NOT `/settings/profile/security`).
    let rect = app.before_outlet_rect;
    click_rect(&mut target, &mut ctx, &mut app, rect);
    assert_eq!(app.router.pathname(), "/settings/security");

    // Return to `/settings/profile` and click relative link AFTER outlet -> `/settings/billing`.
    app.router.push("/settings/profile");
    ctx.frame(&mut target, &mut app);
    ctx.frame(&mut target, &mut app);
    let rect = app.after_outlet_rect;
    click_rect(&mut target, &mut ctx, &mut app, rect);
    assert_eq!(app.router.pathname(), "/settings/billing");

    // Return to `/settings/profile` and click `..` inside child -> `/settings`.
    app.router.push("/settings/profile");
    ctx.frame(&mut target, &mut app);
    ctx.frame(&mut target, &mut app);
    let rect = app.child_up_rect;
    click_rect(&mut target, &mut ctx, &mut app, rect);
    assert_eq!(app.router.pathname(), "/settings");

    // Return to `/settings/profile` and click path-relative `../other` -> `/settings/other`.
    app.router.push("/settings/profile");
    ctx.frame(&mut target, &mut app);
    ctx.frame(&mut target, &mut app);
    let rect = app.child_path_rel_rect;
    click_rect(&mut target, &mut ctx, &mut app, rect);
    assert_eq!(app.router.pathname(), "/settings/other");
}

#[test]
fn breadcrumbs_via_use_matches_are_complete_before_outlet_renders() {
    let observed = Arc::new(Mutex::new(Vec::<Match>::new()));
    let observed_clone = Arc::clone(&observed);

    struct TestApp {
        router: Router,
        observed: Arc<Mutex<Vec<Match>>>,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let observed = Arc::clone(&self.observed);
            Routes::new()
                .router(&self.router)
                .child(
                    Route::new()
                        .id("root")
                        .path("/")
                        .element(move |ui| {
                            // Read matches BEFORE calling `outlet(ui)` (like a header breadcrumb bar).
                            *observed.lock().unwrap() = use_matches(ui);
                            outlet(ui);
                        })
                        .child(
                            Route::new()
                                .id("org")
                                .path("orgs/:org")
                                .element(|ui| {
                                    outlet(ui);
                                })
                                .child(Route::new().id("member").path("members/:id").element(
                                    |ui| {
                                        ui.text("Member");
                                    },
                                )),
                        ),
                )
                .show(ui);
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::at("/orgs/acme/members/99"),
        observed: observed_clone,
    };
    ctx.frame(&mut target, &mut app);

    let matches = observed.lock().unwrap();
    assert_eq!(matches.len(), 3);
    assert_eq!(matches[0].id.as_deref(), Some("root"));
    assert_eq!(matches[0].pathname, "/");

    assert_eq!(matches[1].id.as_deref(), Some("org"));
    assert_eq!(matches[1].pathname, "/orgs/acme");
    assert_eq!(matches[1].params.get("org"), Some("acme"));
    assert_eq!(matches[1].params.get("id"), None);

    assert_eq!(matches[2].id.as_deref(), Some("member"));
    assert_eq!(matches[2].pathname, "/orgs/acme/members/99");
    assert_eq!(matches[2].params.get("org"), Some("acme"));
    assert_eq!(matches[2].params.get("id"), Some("99"));
}

#[test]
fn redirect_resolves_relative_targets_schedules_repaint_and_does_not_loop() {
    struct TestApp {
        router: Router,
        redirect_calls: usize,
        reached_security: bool,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            Routes::new()
                .router(&self.router)
                .child(
                    Route::new()
                        .path("settings")
                        .render(|app: &mut TestApp, ui| {
                            outlet_with(ui, app);
                        })
                        .children([
                            Route::new().index().render(|app: &mut TestApp, ui| {
                                if Redirect::to("security").replace(true).show(ui) {
                                    app.redirect_calls += 1;
                                }
                            }),
                            Route::new().path("security").render(|app: &mut TestApp, ui| {
                                app.reached_security = true;
                                // Even if a Redirect points to the current location, it must be a no-op.
                                if Redirect::to("/settings/security").replace(true).show(ui) {
                                    app.redirect_calls += 1;
                                }
                                ui.text("Security");
                            }),
                        ]),
                )
                .show_with(ui, self);
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::at("/settings"),
        redirect_calls: 0,
        reached_security: false,
    };

    let output = ctx.frame(&mut target, &mut app);
    assert_eq!(app.router.pathname(), "/settings/security");
    assert_eq!(app.router.history_len(), 1, "replace keeps history length");
    assert!(
        app.reached_security || output.repaint,
        "redirect either settled immediately or scheduled a repaint"
    );

    // Next frame settles on `/settings/security` with zero extra redirects.
    ctx.frame(&mut target, &mut app);
    assert!(app.reached_security);
    assert_eq!(app.redirect_calls, 1);

    ctx.frame(&mut target, &mut app);
    assert_eq!(
        app.redirect_calls, 1,
        "already at target: must not redirect twice"
    );
}

#[test]
fn nested_sub_router_isolates_render_frames() {
    struct TestApp {
        router: Router,
        inner_pattern: Option<String>,
        outer_pattern_after_sub_router: Option<String>,
        outer_splat_after_sub_router: Option<String>,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            Routes::new()
                .router(&self.router)
                .basename("/")
                .child(
                    Route::new().path("settings/*").render(|app: &mut TestApp, ui| {
                        Routes::new()
                            .basename("/settings")
                            .child(Route::new().index().element(|ui| {
                                ui.text("Overview");
                            }))
                            .child(
                                Route::new().path("profile").render(|app: &mut TestApp, ui| {
                                    app.inner_pattern = use_pattern(ui);
                                    ui.text("Profile");
                                }),
                            )
                            .show_with(ui, app);

                        // Outer tree's pattern & params must be restored!
                        app.outer_pattern_after_sub_router = use_pattern(ui);
                        app.outer_splat_after_sub_router =
                            use_params(ui).splat().map(str::to_owned);
                    }),
                )
                .show_with(ui, self);
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::at("/settings/profile"),
        inner_pattern: None,
        outer_pattern_after_sub_router: None,
        outer_splat_after_sub_router: None,
    };

    ctx.frame(&mut target, &mut app);
    assert_eq!(app.inner_pattern.as_deref(), Some("/settings/profile"));
    assert_eq!(
        app.outer_pattern_after_sub_router.as_deref(),
        Some("/settings/*")
    );
    assert_eq!(app.outer_splat_after_sub_router.as_deref(), Some("profile"));
}

#[test]
fn typed_layout_and_layout_fn_work_with_child_outlet() {
    struct ShellLayout {
        header: &'static str,
    }

    impl Layout<Vec<String>> for ShellLayout {
        fn render(
            self: Box<Self>,
            ui: &mut Ui<'_>,
            log: &mut Vec<String>,
            outlet: ChildOutlet<Vec<String>>,
        ) {
            log.push(format!("layout:{}", self.header));
            assert!(outlet.is_present());
            ui.column().children(|ui| {
                ui.heading(self.header);
                outlet.show_with(ui, log);
            });
        }
    }

    struct TestApp {
        router: Router,
        log: Vec<String>,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.log.clear();
            let router = self.router.clone();
            Routes::new()
                .router(&router)
                .child(Route::new().layout(ShellLayout { header: "Main" }).child(
                    Route::new().path("items/:id").render(|log: &mut Vec<String>, ui| {
                        let id = use_params(ui).get("id").unwrap_or("").to_owned();
                        log.push(format!("item:{id}"));
                        ui.text(id);
                    }),
                ))
                .show_with(ui, &mut self.log);
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::at("/items/7"),
        log: Vec::new(),
    };
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.log, ["layout:Main", "item:7"]);
}

#[test]
fn pathless_transparent_group_and_bare_parent_route() {
    struct TestApp {
        router: Router,
        rendered: String,
        outlet_had_child: bool,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            Routes::new()
                .router(&self.router)
                .child(
                    // Transparent group (no path, no view).
                    Route::new().children([
                        Route::new().path("login").render(|app: &mut TestApp, ui| {
                            app.rendered = String::from("login");
                            ui.text("Login");
                        }),
                        // Parent with element and non-index child: matches `/settings` itself too!
                        Route::new()
                            .path("settings")
                            .render(|app: &mut TestApp, ui| {
                                app.rendered = String::from("settings-shell");
                                app.outlet_had_child = outlet_with(ui, app);
                            })
                            .child(
                                Route::new().path("profile").render(|app: &mut TestApp, ui| {
                                    app.rendered = String::from("settings-profile");
                                    ui.text("Profile");
                                }),
                            ),
                    ]),
                )
                .show_with(ui, self);
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::at("/login"),
        rendered: String::new(),
        outlet_had_child: false,
    };

    ctx.frame(&mut target, &mut app);
    assert_eq!(app.rendered, "login");

    app.router.push("/settings");
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.rendered, "settings-shell");
    assert!(!app.outlet_had_child);

    app.router.push("/settings/profile");
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.rendered, "settings-profile");
    assert!(app.outlet_had_child);
}

#[test]
fn search_params_hooks_and_use_match_and_use_resolved_path() {
    struct TestApp {
        router: Router,
        set_btn: Rect,
        replace_btn: Rect,
        matched_user: Option<Match>,
        resolved_sibling: Location,
        query_page: Option<String>,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            Routes::new()
                .router(&self.router)
                .child(
                    Route::new().path("users/:id").render(|app: &mut TestApp, ui| {
                        app.matched_user = use_match(ui, "/users/:id");
                        app.resolved_sibling = use_resolved_path(ui, "../posts?sort=new#top");
                        let search = use_search_params(ui);
                        app.query_page = search.get("page").map(str::to_owned);

                        ui.row().p(12).gap(8).children(|ui| {
                            let b1 = ui.button("Push page=2").response();
                            app.set_btn = b1.rect();
                            if b1.clicked() {
                                let next = search.clone().set("page", "2");
                                use_set_search_params(ui).push(next);
                            }

                            let b2 = ui.button("Replace clear").response();
                            app.replace_btn = b2.rect();
                            if b2.clicked() {
                                let next = search.delete("page");
                                use_set_search_params(ui).replace(next);
                            }
                        });
                    }),
                )
                .show_with(ui, self);
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::at("/users/42?q=rust"),
        set_btn: Rect::default(),
        replace_btn: Rect::default(),
        matched_user: None,
        resolved_sibling: Location::default(),
        query_page: None,
    };

    ctx.frame(&mut target, &mut app);
    assert_eq!(
        app.matched_user.as_ref().and_then(|m| m.params.get("id")),
        Some("42")
    );
    assert_eq!(app.resolved_sibling.pathname, "/posts");
    assert_eq!(app.resolved_sibling.search, "?sort=new");
    assert_eq!(app.resolved_sibling.hash, "#top");
    assert_eq!(app.query_page, None);

    let set_btn = app.set_btn;
    click_rect(&mut target, &mut ctx, &mut app, set_btn);
    assert_eq!(app.router.location().search, "?q=rust&page=2");
    assert_eq!(app.query_page.as_deref(), Some("2"));
    assert_eq!(app.router.history_len(), 2);

    let replace_btn = app.replace_btn;
    click_rect(&mut target, &mut ctx, &mut app, replace_btn);
    assert_eq!(app.router.location().search, "?q=rust");
    assert_eq!(app.query_page, None);
    assert_eq!(app.router.history_len(), 2, "replace keeps history length");
}

#[test]
fn per_window_provide_isolates_multiple_contexts_without_global_init() {
    struct WindowApp {
        about_rect: Rect,
        current_path: String,
    }

    impl App for WindowApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            provide(ui, |ui| {
                self.current_path = use_location(ui).pathname;
                ui.column().p(12).gap(8).children(|ui| {
                    self.about_rect = NavLink::new("/about", "About").show(ui).rect();
                    Routes::new()
                        .child(Route::new().index().element(|ui| {
                            ui.text("Home");
                        }))
                        .child(Route::new().path("about").element(|ui| {
                            ui.text("About");
                        }))
                        .show(ui);
                });
            });
        }
    }

    let (mut t1, mut c1) = offscreen();
    let (mut t2, mut c2) = offscreen();
    let mut win1 = WindowApp {
        about_rect: Rect::default(),
        current_path: String::new(),
    };
    let mut win2 = WindowApp {
        about_rect: Rect::default(),
        current_path: String::new(),
    };

    c1.frame(&mut t1, &mut win1);
    c2.frame(&mut t2, &mut win2);
    assert_eq!(win1.current_path, "/");
    assert_eq!(win2.current_path, "/");

    // Navigate only in window 1.
    let rect1 = win1.about_rect;
    click_rect(&mut t1, &mut c1, &mut win1, rect1);
    c2.frame(&mut t2, &mut win2);

    assert_eq!(win1.current_path, "/about");
    assert_eq!(win2.current_path, "/", "window 2 must remain independent");
}

#[test]
fn nav_link_sidebar_and_custom_children_work_in_real_frames() {
    struct TestApp {
        router: Router,
        sidebar_settings_rect: Rect,
        custom_home_rect: Rect,
        custom_home_active: bool,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let router = self.router.clone();
            router.scope(ui, |ui| {
                let t = ui.theme();
                ui.column().w(220).p(12).gap(8).children(|ui| {
                    self.sidebar_settings_rect =
                        NavLink::new("/settings", "Settings").sidebar().badge(3).show(ui).rect();

                    let (_, resp) = NavLink::to("/")
                        .style(Style::row().p(8).rounded(6))
                        .active(|s| s.bg(t.muted))
                        .children(ui, |ui, active| {
                            self.custom_home_active = active;
                            ui.text("Custom Home");
                        });
                    self.custom_home_rect = resp.rect();
                });
            });
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::new(),
        sidebar_settings_rect: Rect::default(),
        custom_home_rect: Rect::default(),
        custom_home_active: false,
    };

    ctx.frame(&mut target, &mut app);
    assert!(app.custom_home_active);

    let settings_rect = app.sidebar_settings_rect;
    click_rect(&mut target, &mut ctx, &mut app, settings_rect);
    assert_eq!(app.router.pathname(), "/settings");
    assert!(!app.custom_home_active);

    // Even when on `/settings/profile` (prefix-active), clicking `/settings` sidebar navigates back.
    app.router.push("/settings/profile");
    ctx.frame(&mut target, &mut app);
    let settings_rect = app.sidebar_settings_rect;
    click_rect(&mut target, &mut ctx, &mut app, settings_rect);
    assert_eq!(app.router.pathname(), "/settings");

    let custom_rect = app.custom_home_rect;
    click_rect(&mut target, &mut ctx, &mut app, custom_rect);
    assert_eq!(app.router.pathname(), "/");
    assert!(app.custom_home_active);
}

#[test]
fn use_blocker_intercepts_resets_and_proceeds() {
    struct TestApp {
        router: Router,
        dirty: bool,
        action: Option<&'static str>,
        home_rect: Rect,
        blocker_state: BlockerState,
        blocked_target: Option<String>,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let router = self.router.clone();
            router.scope(ui, |ui| {
                ui.column().p(12).gap(8).children(|ui| {
                    self.home_rect = NavLink::new("/", "Home").show(ui).rect();
                    Routes::new()
                        .child(Route::new().index().element(|ui| {
                            ui.text("Home");
                        }))
                        .child(Route::new().path("editor").render(|app: &mut TestApp, ui| {
                            let blocker = use_blocker(ui, app.dirty);
                            app.blocker_state = blocker.state();
                            app.blocked_target = blocker.location().map(|loc| loc.pathname.clone());

                            match app.action.take() {
                                Some("reset") => blocker.reset(ui),
                                Some("proceed") => {
                                    app.dirty = false;
                                    blocker.proceed(ui);
                                }
                                _ => {}
                            }
                            ui.text("Editor");
                        }))
                        .show_with(ui, self);
                });
            });
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::at("/editor"),
        dirty: true,
        action: None,
        home_rect: Rect::default(),
        blocker_state: BlockerState::Unblocked,
        blocked_target: None,
    };

    ctx.frame(&mut target, &mut app);
    assert_eq!(app.blocker_state, BlockerState::Unblocked);

    // Click Home while dirty -> intercepted!
    let home_rect = app.home_rect;
    click_rect(&mut target, &mut ctx, &mut app, home_rect);
    assert_eq!(app.router.pathname(), "/editor");
    assert_eq!(app.blocker_state, BlockerState::Blocked);
    assert_eq!(app.blocked_target.as_deref(), Some("/"));

    // Reset clears the block and keeps us on `/editor`.
    app.action = Some("reset");
    ctx.frame(&mut target, &mut app);
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.router.pathname(), "/editor");
    assert_eq!(app.blocker_state, BlockerState::Unblocked);

    // Click Home again -> blocked again -> proceed completes navigation to `/`.
    let home_rect = app.home_rect;
    click_rect(&mut target, &mut ctx, &mut app, home_rect);
    assert_eq!(app.blocker_state, BlockerState::Blocked);

    app.action = Some("proceed");
    ctx.frame(&mut target, &mut app);
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.router.pathname(), "/");
}

#[test]
fn route_keying_preserves_layout_local_state_and_resets_child_local_state() {
    struct TestApp {
        router: Router,
        layout_token: u32,
        child_token: u32,
        next_token: u32,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            Routes::new()
                .router(&self.router)
                .child(
                    Route::new()
                        .path("/")
                        .render(|app: &mut TestApp, ui| {
                            app.layout_token = ui.local("token", || {
                                app.next_token += 1;
                                app.next_token
                            });
                            outlet_with(ui, app);
                        })
                        .children([Route::new().path("users/:id").render(
                            |app: &mut TestApp, ui| {
                                app.child_token = ui.local("token", || {
                                    app.next_token += 1;
                                    app.next_token
                                });
                            },
                        )]),
                )
                .show_with(ui, self);
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::at("/users/1"),
        layout_token: 0,
        child_token: 0,
        next_token: 0,
    };

    ctx.frame(&mut target, &mut app);
    let initial_layout = app.layout_token;
    let user1_child = app.child_token;
    assert!(initial_layout > 0);
    assert!(user1_child > initial_layout);

    // Staying on `/users/1` preserves both.
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.layout_token, initial_layout);
    assert_eq!(app.child_token, user1_child);

    // Navigating to `/users/2` preserves layout local state, resets child local state!
    app.router.push("/users/2");
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.layout_token, initial_layout);
    assert_ne!(app.child_token, user1_child);
}

#[test]
#[should_panic(expected = "no active router in scope")]
fn calling_hook_outside_router_scope_panics_loudly() {
    struct BadApp;
    impl App for BadApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let _ = use_location(ui);
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = BadApp;
    ctx.frame(&mut target, &mut app);
}

#[test]
#[should_panic(expected = "Outlet state type mismatch")]
fn calling_stateless_outlet_inside_stateful_routes_panics_loudly() {
    struct MyState;
    struct BadApp(MyState);

    impl App for BadApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            Routes::new()
                .child(
                    Route::new()
                        .path("/")
                        .render(|_state: &mut MyState, ui| {
                            // Wrong: should be `outlet_with(ui, state)`!
                            outlet(ui);
                        })
                        .child(Route::new().index().render(|_state: &mut MyState, ui| {
                            ui.text("Child");
                        })),
                )
                .show_with(ui, &mut self.0);
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = BadApp(MyState);
    ctx.frame(&mut target, &mut app);
}

#[test]
fn system_back_and_forward_inputs_and_bitmap_icons_work_in_cpui_0_2() {
    let bitmap = cpui::Bitmap::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap();

    struct TestApp {
        router: Router,
        bitmap: cpui::Bitmap,
    }

    impl App for TestApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let router = self.router.clone();
            let icon = &self.bitmap;
            router.scope(ui, |ui| {
                use_navigate(ui).handle_system_nav();
                ui.row().gap(4).children(|ui| {
                    Link::new("/about", "About").icon(icon).show(ui);
                    NavLink::new("/settings", "Settings").icon(icon).sidebar().show(ui);
                });
            });
        }
    }

    let (mut target, mut ctx) = offscreen();
    let mut app = TestApp {
        router: Router::new(),
        bitmap,
    };
    app.router.push("/about");
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.router.pathname(), "/about");

    // System Back button moves back in history.
    ctx.input.back = true;
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.router.pathname(), "/");

    // System Forward button moves forward in history.
    ctx.input.forward = true;
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.router.pathname(), "/about");
}
