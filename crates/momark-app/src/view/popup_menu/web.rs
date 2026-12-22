//! 右栏专用菜单。布局、鼠标命中与原生前景图共用同一组逻辑坐标。
use super::*;
use crate::icons::{Shape, SvgIcon};
use crate::app::right_panel::PanelHit;

const WIDTH: f32 = 248.;
const HEIGHT: f32 = 10. + 34. + 5. * 30. + 2. * 10.5;
const RADIUS: f32 = 11.;
const ZOOM: &[Shape] = &[Shape::Circle(7.,7.,4.3), Shape::Path("M10.2 10.2l3.3 3.3")];
const FIT: &[Shape] = &[Shape::Path("M2.5 3.5v9M13.5 3.5v9M5 8h6M6.8 6.2 5 8l1.8 1.8M9.2 6.2 11 8l-1.8 1.8")];
const MOBILE: &[Shape] = &[Shape::Rect(4.6,2.,6.8,12.,1.8),Shape::Path("M7.3 12h1.4")];
const EXTERNAL: &[Shape] = &[Shape::Path("M9 2.5h4.5V7M13.2 2.8 7.4 8.6M11.5 9.5v2.7a1.3 1.3 0 0 1-1.3 1.3H3.8a1.3 1.3 0 0 1-1.3-1.3V5.8a1.3 1.3 0 0 1 1.3-1.3h2.7")];
const LINK: &[Shape] = &[Shape::Path("M6.9 9.1a2.6 2.6 0 0 0 3.7 0l2.1-2.1a2.6 2.6 0 0 0-3.7-3.7l-.8.8M9.1 6.9a2.6 2.6 0 0 0-3.7 0L3.3 9a2.6 2.6 0 0 0 3.7 3.7l.8-.8")];
const CHECK: &[Shape] = &[Shape::Path("M3.5 8.4l2.9 2.8 6.1-6.4")];
const CLOSE: &[Shape] = &[Shape::Path("M4.5 4.5l7 7M11.5 4.5l-7 7")];

pub(super) fn layout(app: &App, popup: &mut PopupMenu) {
    let level = &mut popup.levels[0];
    let point = app.hits.right_panel.iter().find(|(_,h)| *h==PanelHit::Menu)
        .map_or(popup.at, |(r,_)| (r.right(),r.y+34.));
    let card = ui::place_at_point(app.layout.window, (WIDTH, HEIGHT), ui::PointPlacement {
        point, margin: 6., right_aligned:true, anchor_y_offset:0.,
    });
    level.rect = card;
    level.content = HEIGHT;
    level.scroll = level.scroll.clamp(0.,(HEIGHT-card.h).max(0.));
    let y = card.y + POPUP_PAD - drawn_scroll(level.scroll);
    let x = card.right()-8.-106.+1.;
    level.row_rects = vec![Rect::new(x,y+4.,26.,24.), Rect::new(x+26.,y+4.,52.,24.), Rect::new(x+78.,y+4.,26.,24.)];
    let mut top = y+34.;
    for row in level.rows.iter().skip(3) {
        let h = if matches!(row, PopupRow::Separator) {10.5} else {30.};
        level.row_rects.push(Rect::new(card.x+5.,top,card.w-10.,h));
        top+=h;
    }
}

/// macOS 的网页是独立 NSView；交给原生前景层合成。其余平台及离屏测试直接画。
pub(super) fn draw(app: &App, frame: &mut Frame<'_>, popup: &PopupMenu, pose: Pose) {
    #[cfg(target_os="macos")]
    if app.has_window_handle() && app.hits.right_panel_web.is_some() { return; }
    let r = popup.levels[0].rect;
    draw_posed(frame,app.layout.window,RADIUS,Some(app.ui_tokens.shadows.menu),pose, |f| {
        paint(app,f,popup,(0.,0.)); (r,())
    });
}

fn paint(app: &App, f: &mut Frame<'_>, popup: &PopupMenu, origin: (f32,f32)) {
    let l=&popup.levels[0];
    let local=|r:Rect| Rect::new(r.x-origin.0,r.y-origin.1,r.w,r.h);
    let card=local(l.rect);
    let c=app.ui_tokens.colors;
    let dark=app.ui_tokens.dark;
    let black=Color::hex(0);
    let (blur,dy,alpha,near,border)=if dark {(40.,16.,0.6,0.3,Color::hex(0xffffff).alpha(0.1))} else {(36.,14.,0.2,0.06,Color::hex(0x0b0b0b).alpha(0.12))};
    let covered=Some(f.covered(card,RADIUS));
    f.shadow(card.inset(8.,8.),3.,blur,dy,black.alpha(alpha),covered);
    f.shadow(card,RADIUS,8.,3.,black.alpha(near),covered);
    f.rounded(card,c.surface_2,RADIUS);
    let border_path=icons::rounded_outline(card.x-0.25,card.y-0.25,card.w+0.5,card.h+0.5,RADIUS+0.25);
    f.stroke(&border_path,0.5,border,f.bounds());
    let icon_label=|f:&mut Frame<'_>,r:Rect,shapes:&'static [Shape],text:&str,done:bool| {
        let icon=SvgIcon{stroke_width:1.35,shapes};
        icons::svg_icon(f,&icon,(r.x+8.5,r.y+r.h/2.-7.5),15.,if done { c.accent } else {c.muted},card);
        label(f,app,12.,(r.x+33.,r),text,if done { c.accent } else {c.ink},card);
    };
    let first=local(l.row_rects[0]);
    let step=Rect::new(first.x-1.,first.y-1.,106.,26.);
    let page=app.right_panel.page();
    let percent=format!("{:.0}%",page.map_or(1.,|p|p.zoom)*100.);
    icon_label(f,Rect::new(card.x+5.,step.y,card.w-10.,step.h), ZOOM,"缩放",false);
    f.rect_clipped(step,c.hover,8.,card);
    for (i,(row,r)) in l.rows.iter().zip(&l.row_rects).enumerate() {
        let r=local(*r);
        if matches!(row,PopupRow::Separator) {
            f.rect_clipped(Rect::new(r.x+8.,r.y+5.,r.w-16.,0.5),c.line,0.,card);
            continue;
        }
        let hot=l.hover==Some(i) && row.selectable();
        if i<3 {
            if hot {
                let bg=if dark {Color::hex(0xffffff).alpha(0.1)} else {c.surface_2};
                f.rect_clipped(r,bg,7.,card);
                f.stroke(&icons::rounded_outline(r.x,r.y,r.w,r.h,7.),0.5,c.line_strong,card);
            }
            if i==1 {
                let weight=Faux{weight:Some(500),..Default::default()};
                let w=f.measure_faux(FontKind::Mono,weight,11.,&percent);
                let fg=if page.is_some_and(|p|p.fit_width) {c.accent} else {c.ink};
                f.text_faux(FontKind::Mono,weight,11.,r.x+(r.w-w)/2.,ui_baseline(app,r,11.),&percent,fg,card);
            } else {
                let shapes: &'static [Shape]=if i==0 {&[Shape::Path("M4 8h8")]} else {&[Shape::Path("M4 8h8M8 4v8")]};
                let fg=if hot {c.ink} else if row.selectable() {c.muted} else {c.muted.alpha(0.38)};
                icons::svg_icon(f,&SvgIcon{stroke_width:1.35,shapes},(r.x+5.5,r.y+4.5),15.,fg,card);
            }
            continue;
        }
        if hot { f.rect_clipped(r,c.menu_item_hover,7.,card); }
        let done=i==7 && popup.copied_until.is_some();
        let icon=match i {3=>FIT,4=>MOBILE,6=>EXTERNAL,7 if done=>CHECK,7=>LINK,9=>CLOSE,_=>continue};
        let (PopupRow::Item{label,..}|PopupRow::Switch{label,..})=row else {continue};
        f.with_opacity(if row.selectable(){1.}else{0.38},|f|{
            icon_label(f,r,icon,if done {"已复制链接"} else {&label.title},done);
            if let PopupRow::Switch{on,..}=row {
                let track=Rect::new(r.right()-32.,r.y+8.,24.,14.);
                f.rect_clipped(track,if *on {c.accent} else {c.ink.alpha(0.16)},7.,card);
                let dot=Rect::new(track.x+if *on {12.}else{2.},track.y+2.,10.,10.);
                f.within(card,|f|f.shadow(dot,5.,2.,1.,black.alpha(0.2),None));
                f.rect_clipped(dot,Color::hex(0xffffff),5.,card);
            }
        });
    }
}

#[cfg(target_os="macos")]
pub(crate) fn native(app: &App, renderer: &mut momark_render::Renderer) -> Option<crate::macos::browser::MenuLayer> {
    let (popup,pose)=if let Some(p)=app.popup().filter(|p|p.web) {
        (p,popup_enter(p.opened,true))
    } else {
        let (p,_,clock)=app.motion.popup_ghost.as_ref().filter(|(p,_,_)|p.web)?;
        (p,popup_leave(*clock,true))
    };
    let card=popup.levels[0].rect;
    if card.w<=0. || card.h<=0. {return None;}
    // 阴影也属于透明图。以右上角为原点缩放，网页本身不参与截图或重排。
    let bounds=card.inset(-34.,-48.);
    let image=renderer.draw_transparent(bounds.w,bounds.h,|f|paint(app,f,popup,(bounds.x,bounds.y)));
    let rect=Rect::new(card.right()+(bounds.x-card.right())*pose.scale,
        card.y+(bounds.y-card.y)*pose.scale+pose.offset.1,bounds.w*pose.scale,bounds.h*pose.scale);
    Some(crate::macos::browser::MenuLayer{image,rect,opacity:pose.opacity})
}
