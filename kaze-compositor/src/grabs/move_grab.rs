//! Move grab is the state of a composer during which the client window is being dragged around.
//!
//! eg. Usually whenever a user clicks on the app's titlebar and starts dragging, the compositors
//! enters a MoveSurfaceGrab state.

use crate::Kaze;
use smithay::{
    desktop::Window,
    input::pointer::{
        AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
        GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
        GestureSwipeUpdateEvent, GrabStartData as PointerGrabStartData, MotionEvent, PointerGrab,
        PointerInnerHandle, RelativeMotionEvent,
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point},
};

pub struct MoveSurfaceGrab {
    pub start_data: PointerGrabStartData<Kaze>,
    pub window: Window,
    pub initial_window_location: Point<i32, Logical>,
    /// Ya hemos comprobado si había que desencajarla
    pub desencajada: bool,
}

impl PointerGrab<Kaze> for MoveSurfaceGrab {
    fn motion(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        _focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        // While the grab is active, no client has pointer focus
        handle.motion(data, None, event);

        // Si estaba maximizada o encajada, recupera su tamaño al empezar a moverla
        if !self.desencajada {
            self.desencajada = true;
            if let Some(nueva) = data.desencajar(&self.window, event.location) {
                self.initial_window_location = nueva;
                self.start_data.location = event.location;
            }
        }

        let delta = event.location - self.start_data.location;
        let mut new_location = self.initial_window_location.to_f64() + delta;
        // Que la barra de título (la que pone Kaze) no se salga por arriba: si no,
        // no habría por dónde volver a cogerla
        let alto_barra = data.alto_barra(&self.window) as f64;
        if alto_barra > 0.0
            && let Some(pantalla) = data.salida_en(event.location).and_then(|s| data.space.output_geometry(&s))
        {
            new_location.y = new_location.y.max(pantalla.loc.y as f64 + alto_barra);
        }
        data.space
            .map_element(self.window.clone(), new_location.to_i32_round(), true);
        // ¿Estamos en un borde de la pantalla? (para encajar al soltar)
        data.mover_arrastre(event.location);
    }

    fn relative_motion(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);

        // The button is a button code as defined in the
        // Linux kernel's linux/input-event-codes.h header file, e.g. BTN_LEFT.
        const BTN_LEFT: u32 = 0x110;

        if !handle.current_pressed().contains(&BTN_LEFT) {
            // No more buttons are pressed, release the grab.
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn axis(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        details: AxisFrame,
    ) {
        handle.axis(data, details)
    }

    fn frame(&mut self, data: &mut Kaze, handle: &mut PointerInnerHandle<'_, Kaze>) {
        handle.frame(data);
    }

    fn gesture_swipe_begin(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        event: &GestureSwipeBeginEvent,
    ) {
        handle.gesture_swipe_begin(data, event)
    }

    fn gesture_swipe_update(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        event: &GestureSwipeUpdateEvent,
    ) {
        handle.gesture_swipe_update(data, event)
    }

    fn gesture_swipe_end(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        event: &GestureSwipeEndEvent,
    ) {
        handle.gesture_swipe_end(data, event)
    }

    fn gesture_pinch_begin(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        event: &GesturePinchBeginEvent,
    ) {
        handle.gesture_pinch_begin(data, event)
    }

    fn gesture_pinch_update(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        event: &GesturePinchUpdateEvent,
    ) {
        handle.gesture_pinch_update(data, event)
    }

    fn gesture_pinch_end(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        event: &GesturePinchEndEvent,
    ) {
        handle.gesture_pinch_end(data, event)
    }

    fn gesture_hold_begin(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        event: &GestureHoldBeginEvent,
    ) {
        handle.gesture_hold_begin(data, event)
    }

    fn gesture_hold_end(
        &mut self,
        data: &mut Kaze,
        handle: &mut PointerInnerHandle<'_, Kaze>,
        event: &GestureHoldEndEvent,
    ) {
        handle.gesture_hold_end(data, event)
    }

    fn start_data(&self) -> &PointerGrabStartData<Kaze> {
        &self.start_data
    }

    fn unset(&mut self, data: &mut Kaze) {
        // Se ha soltado: encaja si estaba en un borde y "aterriza"
        data.terminar_arrastre();
    }
}
