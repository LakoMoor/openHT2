//! The player's vehicle run entirely by the code ported from the original: the constructor
//! `_Car_V::_Car_V` (`0x4ebd00`) and the step `_Car_V::run1` (`0x4fdc80`), on a flat memory image
//! with the original's field offsets. The world they collide with is the scene graph of the
//! map's rooms ([`crate::world`]); a scene without rooms falls back to the drawn ground
//! ([`MeshWorld`]).

#[cfg(test)]
mod mode_integration_tests {
    use super::*;
    #[test]
    #[ignore="requires HT2_GAME installed game data"]
    fn radar_signal_drives_cockpit_lamp_and_is_consumed() {
        let game=std::path::PathBuf::from(std::env::var("HT2_GAME").unwrap());
        let world=crate::load_world(&game,"ENV",None).unwrap();let params=&world.truck.params;let data=std::fs::read(game.join("vehicle.tech")).unwrap();
        let mut car=SimCar::new(&data,params.record,&params.wheel_nodes,&params.add_nodes,&world.ground,world.spawn.0+Vec3::Z*world.spawn.2,world.spawn.1).unwrap();
        globals::install_clock(&mut car.m,CLOCK,0.,0.1);car.m.set_u32(CAR+0x5400,1);car.m.set_f32(CAR+0x51d8,0.5);
        car.update_radar_panel();assert_eq!(car.radar_lamp(),2);assert_eq!(car.radar_sound(),Some(1.));assert_eq!(car.m.f32(CAR+0x51d8),0.);
        car.update_radar_panel();assert_eq!(car.radar_lamp(),0);assert_eq!(car.radar_sound(),None);
    }
    #[test]
    #[ignore="requires HT2_GAME installed game data"]
    fn traffic_event_bridge_uses_slot_pose_and_live_owner() {
        use ht2_formats::b3d::{Data,Node};
        let game=std::path::PathBuf::from(std::env::var("HT2_GAME").unwrap());
        let world=crate::load_world(&game,"ENV",None).unwrap();let net=&world.ground.roads;
        let params=&world.truck.params;let data=std::fs::read(game.join("vehicle.tech")).unwrap();
        let mut car=SimCar::new(&data,params.record,&params.wheel_nodes,&params.add_nodes,&world.ground,world.spawn.0+Vec3::Z*world.spawn.2,world.spawn.1).unwrap();
        let pos=world.spawn.0;let place=net.nearest([pos.x as f64,pos.y as f64,pos.z as f64]).unwrap();
        let ai_world=ht2_sim::world::World::new_game(&game,&game.join("ENV"),net.clone(),1.,Some(ht2_sim::road::Spot::Road(place)));
        let player=ai_world.players.iter().position(|p|p.kind!=0 && p.kind!=1 && p.kind!=5).unwrap();
        car.set_ai_world(ai_world,1,&[]);let body=car.traffic[0].0;assert!(car.place_car(&world.ground,body,place,params.record as i32));
        car.slot_player[0]=Some(player);
        let event=Node{name:"Obstacle".into(),kind:13,names:vec![],data:Data::CollisionVolume{sphere:[0.;4],volume_kind:0,geometry:vec![],surface:[29,0],params:vec![]},children:vec![],list:0};
        let room=Node{name:"Room".into(),kind:19,names:vec![],data:Data::Other,children:vec![event],list:0};
        let scene=crate::event_scene::EventScene::from_node(&room).unwrap();let wrapper=0x1a000000;let driver=0x1b000000;let id=0x1c000000;let flags=0x1d000000;
        car.bind_event_scene(&scene,wrapper,"Room").unwrap();car.m.set_u32(wrapper+0x5460,driver);car.m.set_u32(wrapper+0x509c,id);car.m.set_u32(0x696338,0x1e000000);
        let mut heap=crate::event_heap::EventHeap::default();
        assert!(!car.update_traffic_scene_events(1,wrapper,id,flags,&mut heap));
        assert!(!car.update_traffic_scene_events(0,wrapper,id+4,flags,&mut heap));
        assert!(car.update_traffic_scene_events(0,wrapper,id,flags,&mut heap));
        let owner=&car.ai_world.as_ref().unwrap().players[player];assert!(!owner.full_speed);assert_eq!(owner.drag,100.);
        for i in 0..3 {assert_eq!(car.m.u32(0x721298+i*4),car.m.u32(body+0x34+i*4));}
        heap.clear_vehicle(&mut car.m,wrapper);
        let event=Node{name:"Remove".into(),kind:13,names:vec![],data:Data::CollisionVolume{sphere:[0.;4],volume_kind:0,geometry:vec![],surface:[0xcc0,0],params:vec![]},children:vec![],list:0};
        let room=Node{name:"Room".into(),kind:19,names:vec![],data:Data::Other,children:vec![event],list:0};
        let scene=crate::event_scene::EventScene::from_node(&room).unwrap();car.bind_event_scene(&scene,wrapper,"Room").unwrap();
        assert!(car.update_traffic_scene_events(0,wrapper,id,flags,&mut heap));
        assert!(car.ai_world.as_ref().unwrap().players[player].scene_remove_pending);assert_ne!(car.m.u32(id+0x60)&0x20000,0);
    }
    #[test]
    #[ignore="requires HT2_GAME installed game data"]
    fn traffic_slot_passes_its_owner_flags_to_driver() {
        let game=std::path::PathBuf::from(std::env::var("HT2_GAME").unwrap());
        let world=crate::load_world(&game,"ENV",None).unwrap();let net=&world.ground.roads;
        let params=&world.truck.params;let data=std::fs::read(game.join("vehicle.tech")).unwrap();
        let mut car=SimCar::new(&data,params.record,&params.wheel_nodes,&params.add_nodes,&world.ground,world.spawn.0+Vec3::Z*world.spawn.2,world.spawn.1).unwrap();
        let pos=world.spawn.0;let place=net.nearest([pos.x as f64,pos.y as f64,pos.z as f64]).unwrap();
        let ai_world=ht2_sim::world::World::new_game(&game,&game.join("ENV"),net.clone(),1.,Some(ht2_sim::road::Spot::Road(place)));
        let player=ai_world.players.iter().position(|p|p.kind!=0 && p.kind!=1).unwrap();
        car.set_ai_world(ai_world,1,&[]);let physical=car.traffic[0].0;
        assert!(car.place_car(&world.ground,physical,place,params.record as i32));
        car.traffic[0].1=ai::Driver::new(place);car.slot_player[0]=Some(player);
        {let p=&mut car.ai_world.as_mut().unwrap().players[player];p.flags=0x4000;p.race_index=1;}
        car.m.set_f64(physical+ai::LANE_WIDTH,3.141592653589793);
        car.step_traffic(&world.ground,1./60.);
        assert_eq!(car.m.f64(physical+ai::LANE_WIDTH),3.141592653589793,"special owner preserves lane width");
        car.slot_player[0]=Some(player);car.ai_world.as_mut().unwrap().players[player].flags=0;
        car.step_traffic(&world.ground,1./60.);
        assert_ne!(car.m.f64(physical+ai::LANE_WIDTH),3.141592653589793,"ordinary owner recalculates lane width");
        car.slot_player[0]=Some(player);car.ai_world.as_mut().unwrap().players[player].flags=4;
        car.m.set_f32(physical+0x270c,0.5);car.m.set_f32(physical+0x2710,0.);car.m.set_u32(physical+0x271c,123);
        car.step_traffic(&world.ground,1./60.);
        assert_eq!(car.m.f32(physical+0x270c),0.);assert_eq!(car.m.f32(physical+0x2710),1.);assert_eq!(car.m.u32(physical+0x271c),0);
    }
    #[test]
    #[ignore="requires HT2_GAME installed game data"]
    fn current_physics_pose_drives_installed_event_query() {
        let game=std::path::PathBuf::from(std::env::var("HT2_GAME").unwrap());
        let world=crate::load_world(&game,"ENV",None).unwrap();
        let (_,_,files)=crate::load_scenes(&game,"ENV").unwrap();
        let root=&files[0].nodes[0].name;
        let events=crate::event_scene::EventScene::from_map_files(&game,&files,root).unwrap();
        let params=&world.truck.params;let data=std::fs::read(game.join("vehicle.tech")).unwrap();
        let mut car=SimCar::new(&data,params.record,&params.wheel_nodes,&params.add_nodes,&world.ground,world.spawn.0+Vec3::Z*world.spawn.2,world.spawn.1).unwrap();
        let wrapper=0x1a000000;car.bind_event_scene(&events,wrapper,root).unwrap();
        struct Callback;
        impl ht2_sim::scene_events::EventHooks for Callback {
            fn event(&mut self,_:&mut Mem,callback:u32,_:u32,user:u32){assert_eq!(callback,0x4ce300);assert_eq!(user,0x1a000000);}
        }
        for _ in 0..12 {
            car.step(&world.ground,1./60.,0.,0.,0);
            car.query_scene_events(wrapper,&mut Callback);
            for i in 0..3 {assert_eq!(car.m.u32(0x721298+i*4),car.m.u32(CAR+0x34+i*4));}
        }
        assert!(car.pos().is_finite());
    }
    #[test]
    #[ignore = "requires HT2_GAME installed game data"]
    fn physical_mode_runs_existing_driver_on_installed_scene() {
        let game=std::path::PathBuf::from(std::env::var("HT2_GAME").expect("HT2_GAME"));
        let world=crate::load_world(&game,"ENV",None).unwrap();
        let params=&world.truck.params;let data=std::fs::read(game.join("vehicle.tech")).unwrap();
        let mut car=SimCar::new(&data,params.record,&params.wheel_nodes,&params.add_nodes,&world.ground,
            world.spawn.0+Vec3::Z*world.spawn.2,world.spawn.1).unwrap();
        let wrapper=0x1a000000;let room=car.room();
        let matrix=car.m.read(CAR+0x10,48);car.m.write(wrapper+0x204,&matrix);
        car.m.set_u32(wrapper+0x5460,CAR);car.m.set_u32(wrapper+0x330,room);
        for (i,value) in [0.,3.,0.,0.,0.,0.1].into_iter().enumerate(){car.m.set_f32(wrapper+0x1b0+i as u32*4,value);}
        car.m.set_u32(wrapper+0x2aac,2);
        with_world(&world.ground,car.rooms,|contact|{
            let mut backend=ht2_sim::ai_scene::PhysicalMode{world:contact,diagnostics:vec![]};
            ht2_sim::ai_scene::vehicle_mode(&mut car.m,wrapper,1,&mut backend);
            assert!(backend.diagnostics.is_empty());
        });
        assert_eq!(car.m.u32(wrapper+0x2aac),1);assert_eq!(car.m.u32(CAR+0x2638),3);
        assert_eq!([0,4,8].map(|o|car.m.f32(CAR+0x40+o)),[0.,3.,0.]);
        assert_eq!([0,4,8].map(|o|car.m.f32(CAR+0x58+o)),[0.,0.,0.1]);
        for _ in 0..12 {car.step(&world.ground,1./60.,0.,0.,0);}
        assert!(car.pos().is_finite());assert!(car.body().is_finite());
        with_world(&world.ground,car.rooms,|contact|{
            let mut backend=ht2_sim::ai_scene::PhysicalMode{world:contact,diagnostics:vec![]};
            ht2_sim::ai_scene::vehicle_mode(&mut car.m,wrapper,2,&mut backend);
        });
        assert_eq!(car.m.u32(CAR+0x2638),0);
        for offset in [0x50d0,0x50e8] {assert_eq!(car.m.read(wrapper+offset,12),vec![0;12]);}

        // Compose distance decisions, transition setters, mode owner and driver.
        // Scene/AI query fixtures are explicit; collision world and physics are real.
        struct Owner<'a>{backend:ht2_sim::ai_scene::PhysicalMode<'a>,pose:[f32;12],human:[f32;12]}
        impl ht2_sim::ai_scene::TrajectoryHooks for Owner<'_> {
            fn mode(&mut self,m:&mut Mem,v:u32,value:i32){ht2_sim::ai_scene::vehicle_mode(m,v,value,&mut self.backend);}
            fn world_transform(&mut self,_:&mut Mem,body:u32)->[f32;12] {if body==0x1a000010 {self.pose}else{assert_eq!(body,0x1b000010);self.human}}
            fn publish_flags(&mut self,_:&mut Mem,player:u32,_:u32){assert_eq!(player,0x12345678);}
        }
        impl ht2_sim::ai_scene::PhysicsHooks for Owner<'_> {
            fn player_speed(&mut self,_:&mut Mem,player:u32)->f64 {assert_eq!(player,0x12345678);3.}
            fn player_direction(&mut self,_:&mut Mem,player:u32)->[f32;3] {assert_eq!(player,0x12345678);[0.,1.,0.]}
        }
        let pose: [f32;12]=std::array::from_fn(|i|car.m.f32(CAR+0x10+i as u32*4));
        let flags=wrapper+0x10000;let scenario=0x1c000000;
        car.m.set_u32(0x6d2078,scenario);car.m.set_u32(scenario+0x268,0x1b000000);
        car.m.set_u32(flags,0);
        with_world(&world.ground,car.rooms,|contact|{
            let mut human=pose;human[9]+=30.;
            let mut owner=Owner{backend:ht2_sim::ai_scene::PhysicalMode{world:contact,diagnostics:vec![]},pose,human};
            ht2_sim::ai_scene::update_physics_mode(&mut car.m,wrapper,0x12345678,flags,&mut owner);
            assert_eq!(car.m.u32(flags)&1,1);assert_eq!(car.m.u32(CAR+0x2638),3);
            assert_eq!(car.m.u32(CAR+0x4078),1);
            owner.human[9]=pose[9]+400.;
            ht2_sim::ai_scene::update_physics_mode(&mut car.m,wrapper,0x12345678,flags,&mut owner);
            assert_eq!(car.m.u32(flags)&1,0);assert_eq!(car.m.u32(CAR+0x2638),0);
            assert!(owner.backend.diagnostics.is_empty());
        });
    }

    #[test]
    #[ignore = "requires HT2_GAME installed game data"]
    fn player_traffic_collision_uses_ported_contact_pair() {
        let game = std::path::PathBuf::from(std::env::var("HT2_GAME").expect("HT2_GAME"));
        let world = crate::load_world(&game, "ENV", None).unwrap();
        let params = &world.truck.params;
        let data = std::fs::read(game.join("vehicle.tech")).unwrap();
        let start = world.spawn.0 + Vec3::Z * world.spawn.2;
        let mut car = SimCar::new(&data, params.record, &params.wheel_nodes, &params.add_nodes, &world.ground, start, world.spawn.1).unwrap();
        // Place a stationary traffic vehicle 9 m directly ahead of the player
        let fwd = car.body().y_axis.truncate().normalize();
        let target_pos = car.pos() + fwd * 9.0;
        let tcar = CAR + CAR_STRIDE;
        let (c, s) = (world.spawn.1.cos(), world.spawn.1.sin());
        let mat = [c, s, 0.0, -s, c, 0.0, 0.0, 0.0, 1.0, target_pos.x, target_pos.y, target_pos.z + 0.5];
        let room = car.room();
        let vid = car.vid;
        with_world(&world.ground, car.rooms, |w| ctor::fn_004ebd00(&mut car.m, w, tcar, room, mat, vid));
        let place = world.ground.roads.nearest([target_pos.x as f64, target_pos.y as f64, target_pos.z as f64]).unwrap();
        car.traffic.push((tcar, ai::Driver::new(place)));
        // Accelerate player straight into the traffic vehicle
        let t_pos0 = Vec3::new(car.m.f32(tcar + 0x34), car.m.f32(tcar + 0x38), car.m.f32(tcar + 0x3c));
        for _ in 0..240 {
            car.step(&world.ground, 1.0 / 60.0, 1.0, 0.0, 0);
            if car.vehicle_contacts() > 0 {
                break;
            }
        }
        assert!(car.vehicle_contacts() > 0, "expected player-traffic contact_pair resolution");
        assert!(car.pos().is_finite() && car.speed().is_finite());
        let t_pos1 = Vec3::new(car.m.f32(tcar + 0x34), car.m.f32(tcar + 0x38), car.m.f32(tcar + 0x3c));
        let t_vel = Vec3::new(car.m.f32(tcar + 0xdc), car.m.f32(tcar + 0xe0), car.m.f32(tcar + 0xe4));
        assert!(t_pos1.is_finite() && t_vel.is_finite());
        assert!((t_pos1 - t_pos0).length() > 0.01 || t_vel.length() > 0.1, "expected impulse/separation on traffic car");
    }

    #[test]
    #[ignore = "requires HT2_GAME installed game data"]
    fn police_traffic_triggers_cabin_radar_detector() {
        let game = std::path::PathBuf::from(std::env::var("HT2_GAME").expect("HT2_GAME"));
        let world = crate::load_world(&game, "ENV", None).unwrap();
        let net = &world.ground.roads;
        let params = &world.truck.params;
        let data = std::fs::read(game.join("vehicle.tech")).unwrap();
        let start = world.spawn.0 + Vec3::Z * world.spawn.2;
        let mut car = SimCar::new(&data, params.record, &params.wheel_nodes, &params.add_nodes, &world.ground, start, world.spawn.1).unwrap();
        car.m.set_u32(CAR + 0x5400, 1); // equip radar detector
        let place = net.nearest([start.x as f64, start.y as f64, start.z as f64]).unwrap();
        let ai_world = ht2_sim::world::World::new_game(&game, &game.join("ENV"), net.clone(), 1.0, Some(ht2_sim::road::Spot::Road(place)));
        let cop_idx = ai_world.players.iter().position(|p| p.kind == 5).expect("ENV has police players");
        car.set_ai_world(ai_world, 1, &[]);
        let pcar = car.traffic[0].0;
        let fwd = car.body().y_axis.truncate().normalize();
        let cop_pos = car.pos() + fwd * 30.0;
        let (c, s) = (world.spawn.1.cos(), world.spawn.1.sin());
        let mat = [c, s, 0.0, -s, c, 0.0, 0.0, 0.0, 1.0, cop_pos.x, cop_pos.y, cop_pos.z + 0.5];
        let room = car.room();
        let vid = car.vid;
        with_world(&world.ground, car.rooms, |w| ctor::fn_004ebd00(&mut car.m, w, pcar, room, mat, vid));
        car.slot_player[0] = Some(cop_idx);
        globals::install_clock(&mut car.m, CLOCK, 0.0, 1.0 / 60.0);
        car.update_police_radar();
        car.update_radar_panel();
        assert!(car.radar_lamp() > 0, "expected police within 30 m to light cabin radar lamp");
        assert!(car.radar_sound().is_some(), "expected police within 30 m to trigger radar sound");
        let info = car.hud_info().expect("hud_info from live ai_world");
        assert_eq!(info.money, 40000.0);
        assert!(!info.wanted);
        assert!(info.radar_lamp > 0);
    }

    #[test]
    #[ignore = "requires HT2_GAME installed game data"]
    fn player_can_accept_and_deliver_real_order_on_env() {
        let game = std::path::PathBuf::from(std::env::var("HT2_GAME").expect("HT2_GAME"));
        let world = crate::load_world(&game, "ENV", None).unwrap();
        let net = &world.ground.roads;
        let params = &world.truck.params;
        let data = std::fs::read(game.join("vehicle.tech")).unwrap();
        let start = world.spawn.0 + Vec3::Z * world.spawn.2;
        let mut car = SimCar::new(&data, params.record, &params.wheel_nodes, &params.add_nodes, &world.ground, start, world.spawn.1).unwrap();
        let place = net.nearest([start.x as f64, start.y as f64, start.z as f64]).unwrap();
        let ai_world = ht2_sim::world::World::new_game(&game, &game.join("ENV"), net.clone(), 1.0, Some(ht2_sim::road::Spot::Road(place)));
        car.set_ai_world(ai_world, 1, &[]);
        for _ in 0..30 {
            car.step(&world.ground, 1.0 / 60.0, 0.0, 0.0, 0);
            if !car.available_orders().is_empty() {
                break;
            }
        }
        let offers = car.available_orders();
        assert!(!offers.is_empty(), "expected available orders in ENV new game");
        let money0 = car.hud_info().unwrap().money;
        assert!(car.accept_order(offers[0].town, offers[0].node), "accept_order should load cargo");
        assert_eq!(car.hud_info().unwrap().loads, 1);
        let delivered = car.deliver_orders();
        assert_eq!(delivered, 1);
        assert_eq!(car.hud_info().unwrap().loads, 0);
        assert!(car.hud_info().unwrap().money > money0, "delivering order should pay money");
    }

    #[test]
    #[ignore = "requires HT2_GAME installed game data"]
    fn player_can_refuel_and_repair_on_env() {
        let game = std::path::PathBuf::from(std::env::var("HT2_GAME").expect("HT2_GAME"));
        let world = crate::load_world(&game, "ENV", None).unwrap();
        let net = &world.ground.roads;
        let params = &world.truck.params;
        let data = std::fs::read(game.join("vehicle.tech")).unwrap();
        let start = world.spawn.0 + Vec3::Z * world.spawn.2;
        let mut car = SimCar::new(&data, params.record, &params.wheel_nodes, &params.add_nodes, &world.ground, start, world.spawn.1).unwrap();
        let place = net.nearest([start.x as f64, start.y as f64, start.z as f64]).unwrap();
        let ai_world = ht2_sim::world::World::new_game(&game, &game.join("ENV"), net.clone(), 1.0, Some(ht2_sim::road::Spot::Road(place)));
        car.set_ai_world(ai_world, 1, &[]);
        // Drain half the tank and record a collision hit.
        car.set_fuel_fraction(0.5);
        let half_fuel = car.fuel();
        car.vehicle_contacts = 2;
        let money0 = car.hud_info().unwrap().money;
        let (added, fuel_cost) = car.refuel().expect("refuel should succeed when tank is half empty");
        assert!(added > 10.0 && fuel_cost > 0.0);
        assert!(car.fuel() > half_fuel + 10.0);
        assert!(car.hud_info().unwrap().money < money0);
        let money1 = car.hud_info().unwrap().money;
        let rep_cost = car.repair().expect("repair should succeed after hits");
        assert!(rep_cost > 0.0);
        assert_eq!(car.hud_info().unwrap().contacts, 0);
        assert!(car.hud_info().unwrap().money < money1);
    }
}

use crate::ground::Ground;
use std::collections::HashMap;
use glam::{Mat4, Vec3};
use ht2_sim::contact::World;
use ht2_sim::gearbox::TECH_TABLE;
use ht2_sim::mem::Mem;
use ht2_sim::{ai, contact, ctor, globals, loader, step, tech_rec::RECORD_LEN, tech_system as ts};

const CAR: u32 = 0x1000_0000;
/// The computer vehicles follow the player's in memory, this far apart.
const CAR_STRIDE: u32 = 0x10000;
const CLOCK: u32 = 0x1800_0000;
/// Stands for the room the vehicle is in (the mesh world has only one).
const ROOM: u32 = 0x1900_0000;
/// The surface record returned when the scene has no collision meshes and the drawn ground is
/// used instead: type 1, kind 1 (dry asphalt), no parameters.
const SURFACE: u32 = 0x1900_0100;
/// A stand-in for the scene collision when the map has no rooms: the nearest crossing of the
/// query segment with the drawn ground, all of it dry asphalt.
pub struct MeshWorld<'a> {
    pub ground: &'a Ground,
}

impl World for MeshWorld<'_> {
    fn collide(&mut self, m: &mut Mem, _obj: u32, mode: u32, rec: u32) -> u32 {
        let v = |a: u32| Vec3::new(m.f32(a), m.f32(a + 4), m.f32(a + 8));
        if mode & 4 == 0 {
            return 0;
        }
        let (a, b) = (v(rec + 0x4c), v(rec + 0x58));
        let Some((p, n)) = self.ground.segment_hit(a, b) else { return 0 };
        let surface = SURFACE;
        for (i, c) in p.to_array().iter().enumerate() {
            m.set_f32(rec + 0x34 + 4 * i as u32, *c);
        }
        for (i, c) in n.to_array().iter().enumerate() {
            m.set_f32(rec + 0x40 + 4 * i as u32, *c);
        }
        m.set_u32(rec + 0x64, surface);
        1
    }
}

/// Wheel `Space` transforms of a model (12 floats: three axes, then the origin).
pub type WheelNodes = [Option<[f32; 12]>; 8];

pub struct SimCar {
    m: Mem,
    time: f64,
    /// Stand-in frame counter until the original scene clock owns the viewer.
    radar_ticks: i32,
    radar_lamp: u8,
    radar_sound: Option<f32>,
    /// Whether the scene graph (rooms) is used; otherwise the drawn ground.
    rooms: bool,
    /// Computer vehicles: their address and their driver.
    traffic: Vec<(u32, ai::Driver)>,
    vid: i32,
    /// The player's vehicle driven by the ported computer driver (for demos).
    autopilot: Option<ai::Driver>,
    /// The road module's random generator (`0x68b9c8`), shared by all drivers.
    rng: ht2_sim::road::AiRng,
    /// The AI world of the map (players on the road network); with it, the computer vehicles
    /// are a pool of slots taken by the players whose rooms the AI has loaded.
    ai_world: Option<ht2_sim::world::World>,
    /// Original callback requests awaiting the application's media/menu layer.
    game_actions: Vec<ht2_sim::game_message::Action>,
    slot_player: Vec<Option<usize>>,
    /// The model prefix of the vehicle in each slot, and the `vehicle.tech` record of each
    /// model prefix (set up with its wheel nodes, as the game does for every vehicle type when
    /// it loads them).
    slot_model: Vec<Option<String>>,
    records: HashMap<String, i32>,
    /// Number of vehicle-to-vehicle contact resolutions performed through `contact_pair` (`0x581990`).
    vehicle_contacts: u64,
    /// Accumulated player distance driven, metres (drives the 5-digit odometer).
    odometer_m: f64,
    last_pos: Vec3,
}


/// One available store order from `ht2_sim::world::World` for the player.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct OrderOffer {
    pub town: usize,
    pub node: usize,
    pub from_name: String,
    pub to_name: String,
    pub cargo_name: String,
}

/// Live player economy and police status snapshot from `ht2_sim::world::World`.
#[derive(Clone, Copy, Default)]
pub struct PlayerHudInfo {
    pub money: f64,
    pub share_pct: f64,
    pub loads: usize,
    pub wanted: bool,
    pub radar_lamp: u8,
    #[allow(dead_code)]
    pub contacts: u64,
}

/// What is needed to draw a vehicle.
pub struct Pose {
    pub body: Mat4,
    pub steer: f32,
    pub wheel_angle: [f32; 8],
    pub wheel_drop: [f32; 8],
    /// The model prefix of the vehicle (`None`: the player's).
    pub model: Option<String>,
    /// Not in the scene (a free slot of the pool).
    pub hidden: bool,
}

fn with_world<R>(ground: &Ground, rooms: bool, f: impl FnOnce(&mut dyn World) -> R) -> R {
    if rooms {
        f(&mut crate::world::SceneWorld { scene: &ground.scene })
    } else {
        f(&mut MeshWorld { ground })
    }
}

/// Gear request codes the original's gearbox understands (`+0x2746`).
const REQUEST_REVERSE: i16 = 0x14;
const REQUEST_NEUTRAL: i16 = 0x15;
const REQUEST_DRIVE: i16 = 0x16;

impl SimCar {
    /// Build vehicle `record` of `tech_file` (the contents of `vehicle.tech`) at `pos`, facing
    /// `heading` (0 is +Y, positive turns left).
    pub fn new(tech_file: &[u8], record: usize, wheels: &WheelNodes, add: &WheelNodes, ground: &Ground, pos: Vec3, heading: f32) -> Result<Self, String> {
        let name_len = u32::from_le_bytes(tech_file.get(0..4).ok_or("short vehicle.tech")?.try_into().unwrap()) as usize;
        let hdr = 4 + name_len;
        let rec_len = u32::from_le_bytes(tech_file[hdr + 4..hdr + 8].try_into().unwrap()) as usize;
        let count = u32::from_le_bytes(tech_file[hdr + 8..hdr + 12].try_into().unwrap()) as usize;
        if rec_len != RECORD_LEN || record >= count {
            return Err("unexpected vehicle.tech layout".into());
        }
        let mut m = Mem::new();
        for i in 0..count {
            m.write(TECH_TABLE + (i * RECORD_LEN) as u32, &tech_file[57 + i * rec_len..57 + (i + 1) * rec_len]);
        }
        globals::install_clock(&mut m, CLOCK, 0.0, 0.0);
        globals::install_constants(&mut m);
        contact::install_surface_tables(&mut m);
        for i in 0..3 {
            m.set_f32(0x6974a8 + 4 * i, 1.0);
        }
        m.set_i16(0x696bda, 1); // wheel queries go through the room (set at start-up)
        m.set_u32(globals::RAND_SEED, 1);
        for (o, v) in [(0u32, 1u32), (4, 1), (8, 0), (12, 0)] {
            m.set_u32(SURFACE + o, v);
        }
        ground.scene.install(&mut m);
        let vid = record as i32;
        loader::init_vehicle_nodes(&mut m, vid, wheels, add);
        let (c, s) = (heading.cos(), heading.sin());
        let mat = [c, s, 0.0, -s, c, 0.0, 0.0, 0.0, 1.0, pos.x, pos.y, pos.z];
        // The room of the road place nearest to the start (as the road module places players),
        // else the room whose road is below.
        let named = ground.roads.nearest([pos.x as f64, pos.y as f64, pos.z as f64]).and_then(|p| ground.scene.room_named(ground.roads.room_of(&p)));
        let start_room = named.or_else(|| ground.scene.room_at(&mut m, pos.to_array()));
        let rooms = start_room.is_some();
        let room = start_room.unwrap_or(ROOM);
        with_world(ground, rooms, |w| ctor::fn_004ebd00(&mut m, w, CAR, room, mat, vid));
        // The player starts with the engine running, automatic gearbox, keyboard control.
        m.set_i32(CAR + 0x2774, 1);
        m.set_i32(CAR + 0x2760, 1);
        m.set_i32(CAR + 0x1b24, 2);
        m.set_i16(CAR + 0x2704, 1);
        m.set_i16(CAR + 0x2706, 1);
        ht2_sim::gearbox::fn_004ff770(&mut m, CAR, 1);
        if std::env::var_os("HT2_RADAR").is_some() {
            m.set_u32(CAR + 0x5400, 1);
        }
        let init_pos = Vec3::new(m.f32(CAR + 0x34), m.f32(CAR + 0x38), m.f32(CAR + 0x3c));
        Ok(SimCar { m, time: 0.0, radar_ticks:0, radar_lamp:0, radar_sound:None, rooms, traffic: Vec::new(), vid, autopilot: None, rng: Default::default(), ai_world: None, game_actions: Vec::new(), slot_player: Vec::new(), slot_model: Vec::new(), records: HashMap::new(), vehicle_contacts: 0, odometer_m: 0.0, last_pos: init_pos })
    }

    /// One step of `dt` seconds with the pedals in `0..=1` and the steering keys (-1 right, 1 left).
    /// Let the computer driver drive the player's vehicle from its place on the nearest road.
    pub fn set_autopilot(&mut self, ground: &Ground) {
        let net = &ground.roads;
        let p = self.pos();
        let Some(mut place) = net.nearest([p.x as f64, p.y as f64, p.z as f64]) else { return };
        let t = net.direction(&place, false);
        let fwd = self.body().y_axis;
        if t[0] * (fwd.x as f64) + t[1] * (fwd.y as f64) < 0.0 {
            place.reversed = true;
        }
        let m = &mut self.m;
        ai::init_driver(m, CAR, true);
        m.set_u32(CAR + 0x4078, 1);
        m.set_i16(CAR + 0x2704, 1);
        m.set_i16(CAR + 0x2706, 1);
        m.set_i16(CAR + 0x2746, REQUEST_DRIVE);
        self.autopilot = Some(ai::Driver::new(place));
    }

    pub fn step(&mut self, ground: &Ground, dt: f32, throttle: f32, brake: f32, steer: i32) {
        let m = &mut self.m;
        self.time += dt as f64;
        globals::install_clock(m, CLOCK, self.time, dt as f64);
        if let Some(drv) = &mut self.autopilot {
            let others: Vec<u32> = std::iter::once(CAR).chain(self.traffic.iter().map(|(c, _)| *c)).collect();
            ai::drive(m, CAR, &ground.roads, &mut self.rng, drv, 0, 0, dt as f64, &others);
            with_world(ground, self.rooms, |w| step::fn_004fdc80(m, w, CAR));
            self.step_traffic(ground, dt);
            self.resolve_vehicle_contacts();
            self.update_odometer();
            self.update_police_radar();
            self.update_radar_panel();
            return;
        }
        m.wr8(CAR + 0x2702, (steer > 0) as u8);
        m.wr8(CAR + 0x2703, (steer < 0) as u8);
        let speed = m.f32(CAR + 0xdc8);
        let gear = m.i32(CAR + 0x1c1c);
        let shifting = m.i32(CAR + 0x1c24) != 0;
        // Drive or reverse the way the game's keyboard control picks them: brake at standstill
        // engages reverse, where the brake key is the gas pedal.
        let reversing = gear == 0 && throttle == 0.0;
        let request = if shifting {
            0
        } else if throttle > 0.0 && gear < 2 && speed > -0.5 {
            REQUEST_DRIVE
        } else if brake > 0.0 && throttle == 0.0 && speed < 0.5 && gear != 0 {
            REQUEST_REVERSE
        } else if throttle == 0.0 && brake == 0.0 && speed.abs() < 0.2 && gear != 1 {
            REQUEST_NEUTRAL
        } else {
            0
        };
        m.set_i16(CAR + 0x2746, request);
        let (pedal, braking) = if reversing { (brake, 0.0) } else { (throttle, brake) };
        // Keyboard control as the game has it (+0x2704 = 0, 0x4ff800): +0x2714 is the gas key
        // and +0x2716 the brake key; both ramp up while held. (+0x270c and +0x2710 are the
        // pedals of analog control.)
        m.set_i16(CAR + 0x2704, 0);
        m.set_f32(CAR + 0x270c, 0.0);
        m.set_f32(CAR + 0x2710, 0.0);
        m.set_i16(CAR + 0x2714, (pedal > 0.0) as i16);
        m.set_i16(CAR + 0x2716, (braking > 0.0) as i16);
        with_world(ground, self.rooms, |w| step::fn_004fdc80(m, w, CAR));
        self.step_traffic(ground, dt);
        self.resolve_vehicle_contacts();
        self.update_odometer();
        self.update_police_radar();
        self.update_radar_panel();
    }

    fn update_odometer(&mut self) {
        let p = self.pos();
        let d = (p - self.last_pos).length();
        if d.is_finite() && d < 50.0 {
            self.odometer_m += d as f64;
        }
        self.last_pos = p;
    }

    /// Drive `CAR+0x51d8` from active police vehicles (`kind == 5`) using the ported
    /// `ht2_sim::instruments::police_radar_from_scene` (`0x4d13eb..0x4d1526`).
    fn update_police_radar(&mut self) {
        const POLICE_OBJ: u32 = 0x1e01_0000;
        const POLICE_SUB: u32 = POLICE_OBJ + 0x10;
        const POLICE_STOP: u32 = 0x1e01_8000;
        const POLICE_PARTS: u32 = 0x1e01_8100;
        let Some(world) = &self.ai_world else { return };
        let human_pose: [f32; 12] = std::array::from_fn(|i| self.m.f32(CAR + 0x10 + 4 * i as u32));
        let mut police_slots = Vec::new();
        for (slot, &(pcar, _)) in self.traffic.iter().enumerate() {
            let Some(pi) = self.slot_player.get(slot).copied().flatten() else { continue };
            let Some(pl) = world.players.get(pi) else { continue };
            if pl.kind == 5 {
                police_slots.push((pcar, pl.flags));
            }
        }
        for (pcar, flags) in police_slots {
            let police_pose: [f32; 12] = std::array::from_fn(|i| self.m.f32(pcar + 0x10 + 4 * i as u32));
            self.m.set_i32(POLICE_SUB + 0x5568, 5);
            self.m.set_u32(POLICE_SUB + 0x5450, pcar);
            // Condition gate `fn_00557090(POLICE_OBJ)`: healthy active police car (> 0.3)
            self.m.set_i32(POLICE_OBJ + 0x5080, 1);
            self.m.set_f32(POLICE_OBJ + 0x224, 1.0);
            self.m.set_u32(POLICE_OBJ + 0x5454, POLICE_STOP);
            self.m.set_u32(POLICE_STOP + 12, 0);
            self.m.set_u32(POLICE_OBJ + 0x2540, POLICE_PARTS);
            for i in 0..9u32 {
                self.m.set_i32(POLICE_PARTS + i * 20 + 4, 0);
                self.m.set_i32(POLICE_PARTS + i * 20 + 8, 100);
            }
            ht2_sim::instruments::police_radar_from_scene(&mut self.m, POLICE_SUB, CAR, flags | 0x80000, human_pose, police_pose);
        }
    }

    pub fn odometer_km(&self) -> f64 {
        self.odometer_m * 0.001
    }

    pub fn hud_info(&self) -> Option<PlayerHudInfo> {
        let w = self.ai_world.as_ref()?;
        let p = w.players.iter().find(|p| p.kind == 1)?;
        let wanted = p.police_score > 0.0 || p.hide || p.alarmed || p.scores.iter().any(|&s| s > 0.0);
        Some(PlayerHudInfo {
            money: p.money,
            share_pct: p.share * 100.0,
            loads: p.loads.len(),
            wanted,
            radar_lamp: self.radar_lamp,
            contacts: self.vehicle_contacts,
        })
    }

    pub fn available_orders(&self) -> Vec<OrderOffer> {
        let Some(w) = self.ai_world.as_ref() else { return Vec::new() };
        let Some(human) = w.players.iter().position(|p| p.kind == 1) else { return Vec::new() };
        let truck = w.players[human].vehicle.is_some_and(|v| matches!(w.vehicles[v].kind, 2 | 3));
        let slot_idx = if truck { 0 } else { 1 };
        let mut out = Vec::new();
        for (t, nodes) in w.town_slots.iter().enumerate() {
            for (r, slots) in nodes.iter().enumerate() {
                let Some(ord) = slots[slot_idx].as_ref() else { continue };
                let Some(to) = ord.to else { continue };
                let merch = &w.merchandise[ord.merchandise];
                if merch.flags & 4 != 0 {
                    continue; // skip liquid orders for non-tank trucks
                }
                let from_name = w.towns.get(t).map_or_else(|| format!("T{t}"), |x| x.id.clone());
                let to_name = w.towns.get(to).map_or_else(|| format!("T{to}"), |x| x.id.clone());
                out.push(OrderOffer { town: t, node: r, from_name, to_name, cargo_name: merch.name.clone() });
                if out.len() >= 5 {
                    return out;
                }
            }
        }
        out
    }

    pub fn accept_order(&mut self, town: usize, node: usize) -> bool {
        let Some(w) = self.ai_world.as_mut() else { return false };
        let Some(human) = w.players.iter().position(|p| p.kind == 1) else { return false };
        w.load_order_at(human, town, node, 1e6, self.time).0 == 0
    }

    pub fn deliver_orders(&mut self) -> usize {
        let Some(w) = self.ai_world.as_mut() else { return 0 };
        let Some(human) = w.players.iter().position(|p| p.kind == 1) else { return 0 };
        let targets: Vec<usize> = w.players[human].loads.iter().map(|l| l.to).collect();
        let mut delivered = 0usize;
        for dest in targets {
            let unload_r = w.towns.get(dest).and_then(|t| t.nodes.iter().position(|(_, a)| a & 1 != 0));
            if let Some(r) = unload_r {
                let before = w.players[human].loads.len();
                w.load_order_at(human, dest, r, -1.0, self.time);
                delivered += before.saturating_sub(w.players[human].loads.len());
            }
        }
        if delivered > 0 {
            w.update_rating();
        }
        delivered
    }

    pub fn fuel_fraction(&self) -> f32 {
        self.m.f32(CAR + 0x3ef0 + 0x24)
    }

    pub fn set_fuel_fraction(&mut self, t: f32) {
        self.m.set_f32(CAR + 0x3ef0 + 0x24, t.clamp(0.0, 1.0));
    }

    pub fn export_snapshot(&self, day_hour: f32, pos: Vec3, heading: f32) -> ht2_formats::save::GameSnapshot {
        let money = self.hud_info().map_or(40000.0, |i| i.money);
        ht2_formats::save::GameSnapshot {
            money,
            odometer_m: self.odometer_m,
            day_hour,
            pos: pos.to_array(),
            heading,
            fuel_t: self.fuel_fraction(),
        }
    }

    pub fn apply_snapshot(&mut self, snap: &ht2_formats::save::GameSnapshot) {
        self.odometer_m = snap.odometer_m;
        self.set_fuel_fraction(snap.fuel_t);
        if let Some(w) = self.ai_world.as_mut() {
            if let Some(human) = w.players.iter().position(|p| p.kind == 1) {
                w.players[human].money = snap.money;
                w.update_rating();
            }
        }
    }

    /// Top up the fuel tank (`CAR + 0x3ef0`) to 100%, charging `$2/L` from the player's `World` balance.
    pub fn refuel(&mut self) -> Option<(f32, f64)> {
        let cur = self.fuel();
        let lvl = self.m.i32(CAR + 0x3ef0 + 0x28).clamp(0, 2) as u32;
        let cap = self.m.f32(CAR + 0x3ef0 + 0xc + lvl * 4);
        let need = (cap - cur).max(0.0);
        if need < 0.5 {
            return None;
        }
        let cost = (need as f64) * 2.0;
        let w = self.ai_world.as_mut()?;
        let human = w.players.iter().position(|p| p.kind == 1)?;
        if w.players[human].money < cost {
            return None;
        }
        w.players[human].money -= cost;
        self.set_fuel_fraction(1.0);
        Some((need, cost))
    }

    /// Repair vehicle wear and reset recorded collision hits, charging `$250` from the player's balance.
    pub fn repair(&mut self) -> Option<f64> {
        if self.vehicle_contacts == 0 {
            return None;
        }
        let cost = 250.0;
        let w = self.ai_world.as_mut()?;
        let human = w.players.iter().position(|p| p.kind == 1)?;
        if w.players[human].money < cost {
            return None;
        }
        w.players[human].money -= cost;
        self.vehicle_contacts = 0;
        Some(cost)
    }

    /// Resolve vehicle-to-vehicle overlaps between active bodies (player and traffic) using the
    /// ported two-body contact resolver `ht2_sim::contact_pair::contact_pair` (`0x581990` -> `0x57eae0`).
    /// Proxy `MovingItem` records are bridged from `_Car_V` poses, velocities, masses and inertias;
    /// full engine `MovingItem` ownership in the scene pass is still pending.
    fn resolve_vehicle_contacts(&mut self) {
        const BODY_A: u32 = 0x1e00_0000;
        const BODY_B: u32 = 0x1e00_2000;
        const REC: u32 = 0x1e00_4000;
        let mut active = Vec::with_capacity(1 + self.traffic.len());
        active.push(CAR);
        for (slot, (car, _)) in self.traffic.iter().enumerate() {
            if self.ai_world.is_none() || self.slot_player.get(slot).copied().flatten().is_some() {
                active.push(*car);
            }
        }
        if active.len() < 2 {
            return;
        }
        struct Obb {
            car: u32,
            center: Vec3,
            ax: Vec3,
            ay: Vec3,
            hx: f32,
            hy: f32,
            hz: f32,
            radius: f32,
        }
        let mut boxes = Vec::with_capacity(active.len());
        for &car in &active {
            let m = &self.m;
            let center = Vec3::new(m.f32(car + 0x34), m.f32(car + 0x38), m.f32(car + 0x3c));
            let ax = Vec3::new(m.f32(car + 0x10), m.f32(car + 0x14), 0.0).normalize_or(Vec3::X);
            let ay = Vec3::new(m.f32(car + 0x1c), m.f32(car + 0x20), 0.0).normalize_or(Vec3::Y);
            let n = m.i32(car + 0xdd4).clamp(0, 8) as u32;
            let (mut mx, mut my) = (0.9f32, 2.0f32);
            for k in 0..n {
                mx = mx.max(m.f32(car + 0x1cbc + 12 * k).abs());
                my = my.max(m.f32(car + 0x1cc0 + 12 * k).abs());
            }
            let (hx, hy, hz) = (mx + 0.25, my + 0.85, 1.5);
            let radius = (hx * hx + hy * hy + hz * hz).sqrt();
            boxes.push(Obb { car, center, ax, ay, hx, hy, hz, radius });
        }

        struct Bridge {
            car_a: u32,
            car_b: u32,
            body_a: u32,
            body_b: u32,
        }
        impl ht2_sim::moving_item::ItemVirtuals for Bridge {
            fn virt(&mut self, m: &mut Mem, this: u32, slot: u32, args: &[u32]) {
                let car = if this == self.body_a {
                    self.car_a
                } else if this == self.body_b {
                    self.car_b
                } else {
                    return;
                };
                let v = [m.f32(args[0]), m.f32(args[0] + 4), m.f32(args[0] + 8)];
                if !v.iter().all(|x| x.is_finite()) {
                    return;
                }
                match slot {
                    0x90 => {
                        for i in 0..3 {
                            m.set_f32(car + 0xdc + 4 * i, v[i as usize]);
                        }
                        let fwd = [m.f32(car + 0x1c), m.f32(car + 0x20), m.f32(car + 0x24)];
                        let spd = v[0] * fwd[0] + v[1] * fwd[1] + v[2] * fwd[2];
                        m.set_f32(car + 0xdc8, spd);
                    }
                    0x94 => {
                        for i in 0..3 {
                            m.set_f32(car + 0xe8 + 4 * i, v[i as usize]);
                        }
                    }
                    _ => {}
                }
            }
        }
        impl ht2_sim::contact_resolve::ResolveOwner for Bridge {
            fn report(&mut self, _m: &Mem, _vec: u32, _text: u32, _limit: f32) {}
            fn log(&mut self) {}
        }

        for i in 0..boxes.len() {
            for j in (i + 1)..boxes.len() {
                let (a, b) = (&boxes[i], &boxes[j]);
                let d = a.center - b.center;
                if d.length_squared() > (a.radius + b.radius) * (a.radius + b.radius) {
                    continue;
                }
                if d.z.abs() >= a.hz + b.hz {
                    continue;
                }
                // 2D SAT on the four horizontal OBB axes
                let axes = [a.ax, a.ay, b.ax, b.ay];
                let mut min_pen = f32::INFINITY;
                let mut normal = Vec3::X;
                let mut separated = false;
                for axis in axes {
                    let ra = a.hx * a.ax.dot(axis).abs() + a.hy * a.ay.dot(axis).abs();
                    let rb = b.hx * b.ax.dot(axis).abs() + b.hy * b.ay.dot(axis).abs();
                    let proj = d.dot(axis);
                    let pen = (ra + rb) - proj.abs();
                    if pen <= 0.0 {
                        separated = true;
                        break;
                    }
                    if pen < min_pen {
                        min_pen = pen;
                        normal = if proj >= 0.0 { axis } else { -axis };
                    }
                }
                if separated || !min_pen.is_finite() || min_pen <= 1e-4 {
                    continue;
                }
                let pt = (a.center + b.center) * 0.5;
                let populate = |m: &mut Mem, dst: u32, car: u32, rad: f32| {
                    for off in (0..0x1000u32).step_by(4) {
                        m.set_u32(dst + off, 0);
                    }
                    m.set_u32(dst + 0x188, 2);
                    for k in 0..12u32 {
                        let w = m.u32(car + 0x10 + 4 * k);
                        m.set_u32(dst + 0xc64 + 4 * k, w);
                    }
                    for k in 0..3u32 {
                        let lv = m.u32(car + 0xdc + 4 * k);
                        let av = m.u32(car + 0xe8 + 4 * k);
                        m.set_u32(dst + 0x1a0 + 4 * k, lv);
                        m.set_u32(dst + 0x1ac + 4 * k, av);
                        m.set_u32(dst + 0xce4 + 4 * k, lv);
                        m.set_u32(dst + 0xcf0 + 4 * k, av);
                        let inv_i = m.f32(car + 0x1f48 + 4 * k).max(100.0);
                        m.set_f32(dst + 0xcd8 + 4 * k, inv_i);
                    }
                    let mass = m.f32(car + 0x2640).max(500.0);
                    m.set_f32(dst + 0xcc4, mass);
                    m.set_f32(dst + 0x590, 0.25);
                    m.set_f32(dst + 0xcd0, rad);
                };
                populate(&mut self.m, BODY_A, a.car, a.radius);
                populate(&mut self.m, BODY_B, b.car, b.radius);
                self.m.set_u32(0x6f653c, BODY_B + 0x17c);
                self.m.set_u32(BODY_B + 0x180, 0);
                self.m.set_f32(0x696be0, 1.0);
                for off in (0..0x100u32).step_by(4) {
                    self.m.set_u32(REC + off, 0);
                }
                self.m.set_f32(REC + 0x34, pt.x);
                self.m.set_f32(REC + 0x38, pt.y);
                self.m.set_f32(REC + 0x3c, pt.z);
                self.m.set_f32(REC + 0x40, normal.x);
                self.m.set_f32(REC + 0x44, normal.y);
                self.m.set_f32(REC + 0x48, normal.z);
                self.m.set_u32(REC + 0x74, BODY_B);
                let mut bridge = Bridge { car_a: a.car, car_b: b.car, body_a: BODY_A, body_b: BODY_B };
                ht2_sim::contact_pair::contact_pair(&mut self.m, BODY_A, REC, 0, 1.0, &mut bridge);
                // Separate overlapping bodies proportionally to inverse mass
                let ma = self.m.f32(a.car + 0x2640).max(500.0);
                let mb = self.m.f32(b.car + 0x2640).max(500.0);
                let inv_sum = 1.0 / ma + 1.0 / mb;
                let push_a = normal * (min_pen * (1.0 / ma) / inv_sum);
                let push_b = normal * (min_pen * (1.0 / mb) / inv_sum);
                for (car, delta) in [(a.car, push_a), (b.car, -push_b)] {
                    let x = self.m.f32(car + 0x34) + delta.x;
                    let y = self.m.f32(car + 0x38) + delta.y;
                    self.m.set_f32(car + 0x34, x);
                    self.m.set_f32(car + 0x38, y);
                }
                self.vehicle_contacts += 1;
            }
        }
    }

    #[allow(dead_code)]
    pub fn vehicle_contacts(&self) -> u64 {
        self.vehicle_contacts
    }

    /// Original viewer radar command generation; the frame counter is a
    /// temporary owner until the scene scheduler is integrated. Police must
    /// explicitly publish signal to CAR+51d8.
    fn update_radar_panel(&mut self) {
        const VIEWER:u32=0x1f10_0000;const BODY:u32=1;const LAMP:u32=2;
        self.radar_ticks=self.radar_ticks.wrapping_add(1);
        self.m.set_u32(0x696ca0,CLOCK);self.m.set_i32(CLOCK+0xbb0,self.radar_ticks);
        self.m.set_u32(VIEWER+0x268,CAR);self.m.set_u32(VIEWER+0x1b8,BODY);self.m.set_u32(VIEWER+0x1bc,LAMP);
        let (commands,sound)=ht2_sim::instruments::radar_panel(&mut self.m,VIEWER);self.radar_sound=sound;
        for command in commands {if command.node==LAMP {self.radar_lamp=command.value as u8;}}
    }

    fn step_traffic(&mut self, ground: &Ground, dt: f32) {
        let m = &mut self.m;
        let active: Vec<bool> = (0..self.traffic.len()).map(|k| self.ai_world.is_none() || self.slot_player.get(k).copied().flatten().is_some()).collect();
        let others: Vec<u32> = std::iter::once(CAR).chain(self.traffic.iter().zip(&active).filter(|(_, a)| **a).map(|((c, _), _)| *c)).collect();
        for (slot,((car, drv), on)) in self.traffic.iter_mut().zip(&active).enumerate() {
            if !on {
                continue;
            }
            let owner=self.ai_world.as_ref().and_then(|world|self.slot_player.get(slot).copied().flatten().and_then(|i|world.players.get(i)));
            let (flags,race_index)=owner.map_or((0,0),|p|(p.flags,p.race_index as i32));
            ai::drive(m, *car, &ground.roads, &mut self.rng, drv, flags, race_index, dt as f64, &others);
            with_world(ground, self.rooms, |w| step::fn_004fdc80(m, w, *car));
        }
        self.sync_ai(ground);
    }

    /// Run the AI world with the time and the player's place, and put its players into the
    /// scene or take them out as the AI loads and unloads their objects (`xLoadEntities`): a
    /// moving player whose object is loaded gets a free slot of the pool, at its place, driving
    /// its route; the slot's vehicle reports its place back to the AI world.
    fn sync_ai(&mut self, ground: &Ground) {
        let Some(mut w) = self.ai_world.take() else { return };
        let net = &ground.roads;
        let me = self.pos();
        w.human_pos = Some([me.x as f64, me.y as f64, me.z as f64]);
        if let Some(p) = net.nearest([me.x as f64, me.y as f64, me.z as f64]) {
            w.place_human(ht2_sim::road::Spot::Road(p));
        }
        for (k, slot) in self.slot_player.iter().enumerate() {
            if let Some(pl) = slot {
                w.players[*pl].place = Some(ht2_sim::road::Spot::Road(self.traffic[k].1.place));
            }
        }
        let pool = self.slot_player.len();
        let changes = w.tick(self.time, &mut |loaded, _| loaded.len() < pool);
        for winner in std::mem::take(&mut w.victory_events) {
            let p = &w.players[winner];
            self.game_actions.push(ht2_sim::game_message::victory(w.is_human(winner), p.flags));
        }
        if !changes.is_empty() && std::env::var_os("HT2_AI_LOG").is_some() {
            let ghosts = w.players.iter().filter(|p| p.kind == 8).count();
            let active = self.slot_player.iter().filter(|s| s.is_some()).count();
            eprintln!("t={:.1} ghosts {ghosts} driven {active} loaded {} changes {:?}", self.time, w.loaded.len(), changes);
        }
        // out of the scene: players whose objects are no longer loaded, or who are gone
        for k in 0..self.slot_player.len() {
            if let Some(pl) = self.slot_player[k] {
                if w.players[pl].kind == 0 || !w.in_scene(&w.players[pl]) {
                    self.slot_player[k] = None;
                    w.players[pl].driven = false;
                }
            }
        }
        // into the scene: moving players whose objects are loaded (standing ones are not shown
        // yet)
        for pl in 0..w.players.len() {
            let p = &w.players[pl];
            if p.kind == 0 || p.kind == 1 || p.driven || p.state != 0 || p.route.is_empty() || !w.in_scene(p) {
                continue;
            }
            let Some(ht2_sim::road::Spot::Road(place)) = p.place else { continue };
            let Some(k) = self.slot_player.iter().position(|s| s.is_none()) else { break };
            let route = p.route.clone();
            // the vehicle's own model when it has one, else the player's
            let model = p.vehicle.map(|v| w.vehicles[v].model.clone()).filter(|m| self.records.contains_key(m));
            let vid = model.as_ref().map_or(self.vid, |m| self.records[m]);
            if self.place_car(ground, self.traffic[k].0, place, vid) {
                let mut d = ai::Driver::new(place);
                d.route = route;
                self.traffic[k].1 = d;
                self.slot_player[k] = Some(pl);
                self.slot_model[k] = model;
                w.players[pl].driven = true;
            }
        }
        self.ai_world = Some(w);
    }

    /// Give the vehicles to the AI world `w`: `pool` slots for its players. `models` are the
    /// `vehicle.tech` records with a model: record, model prefix and wheel nodes.
    pub fn set_ai_world(&mut self, w: ht2_sim::world::World, pool: usize, models: &[(usize, String, WheelNodes, WheelNodes)]) {
        for (record, prefix, wheels, add) in models {
            let vid = *record as i32;
            if vid != self.vid {
                loader::init_vehicle_nodes(&mut self.m, vid, wheels, add);
            }
            self.records.insert(prefix.clone(), vid);
        }
        self.slot_model = vec![None; pool];
        self.traffic.clear();
        for k in 0..pool {
            let car = CAR + CAR_STRIDE * (k as u32 + 1);
            self.traffic.push((car, ai::Driver::new(ht2_sim::road::Place { road: 0, node: None, t: 0.0, piece: 0, segment: 0, reversed: false })));
        }
        self.slot_player = vec![None; pool];
        self.ai_world = Some(w);
    }

    /// Build the computer vehicle at `car` at a road place, in the right-hand lane, with its
    /// driver set up (as `add_traffic` does). False when there is no ground there.
    fn place_car(&mut self, ground: &Ground, car: u32, place: ht2_sim::road::Place, vid: i32) -> bool {
        let net = &ground.roads;
        let c = net.coordinates(&place);
        let t = net.direction(&place, false);
        let l = (t[0] * t[0] + t[1] * t[1]).sqrt();
        if l < 1e-6 {
            return false;
        }
        let (fx, fy) = ((t[0] / l) as f32, (t[1] / l) as f32);
        let at = Vec3::new(c[0] as f32 + fy * 1.75, c[1] as f32 - fx * 1.75, c[2] as f32);
        let Some(z) = ground.height_at(at.x, at.y, at.z + 3.0, 0.0) else { return false };
        let pos = Vec3::new(at.x, at.y, z + 1.0);
        let named = ground.scene.room_named(net.room_of(&place));
        let Some(room) = named.or_else(|| ground.scene.room_at(&mut self.m, pos.to_array())).or((!self.rooms).then_some(ROOM)) else { return false };
        let heading = (-fx).atan2(fy);
        let (c, s) = (heading.cos(), heading.sin());
        let mat = [c, s, 0.0, -s, c, 0.0, 0.0, 0.0, 1.0, pos.x, pos.y, pos.z];
        let m = &mut self.m;
                with_world(ground, self.rooms, |w| ctor::fn_004ebd00(m, w, car, room, mat, vid));
        m.set_i32(car + 0x2774, 1);
        m.set_i32(car + 0x2760, 1);
        m.set_i32(car + 0x1b24, 2);
        m.set_i16(car + 0x2704, 1);
        m.set_i16(car + 0x2706, 1);
        ht2_sim::gearbox::fn_004ff770(m, car, 1);
        ai::init_driver(m, car, true);
        m.set_u32(car + 0x4078, 1);
        m.set_i16(car + 0x2746, REQUEST_DRIVE);
        true
    }

    /// Put `count` computer vehicles of the player's type on the roads 60 to 400 m from the
    /// player, in the right-hand lane. Stand-in: the original places traffic from the road
    /// module's own rules (not ported) and with its own vehicle types.
    pub fn add_traffic(&mut self, ground: &Ground, count: usize, seed: u32) {
        let net = &ground.roads;
        let me = self.pos();
        let mut taken: Vec<Vec3> = vec![me];
        let mut rng = seed | 1;
        let mut next = move || {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            rng
        };
        for _ in 0..count * 200 {
            if self.traffic.len() >= count || net.roads.is_empty() {
                break;
            }
            let road = next() as usize % net.roads.len();
            let mut place = net.road_start(road);
            let mut d = (next() % 1000) as f64 * 0.001 * net.roads[road].length;
            net.advance(&mut place, &mut d);
            place.node = None;
            if next() & 1 == 1 {
                place.reversed = true;
            }
            let c = net.coordinates(&place);
            let t = net.direction(&place, false);
            let l = (t[0] * t[0] + t[1] * t[1]).sqrt();
            if l < 1e-6 {
                continue;
            }
            let (fx, fy) = ((t[0] / l) as f32, (t[1] / l) as f32);
            let at = Vec3::new(c[0] as f32 + fy * 1.75, c[1] as f32 - fx * 1.75, c[2] as f32);
            let dist = (at - me).truncate().length();
            if !(60.0..=400.0).contains(&dist) || taken.iter().any(|p| (*p - at).length() < 20.0) {
                continue;
            }
            let Some(z) = ground.height_at(at.x, at.y, at.z + 3.0, 0.0) else { continue };
            let pos = Vec3::new(at.x, at.y, z + 1.0);
            let car = CAR + CAR_STRIDE * (self.traffic.len() as u32 + 1);
            let named = ground.scene.room_named(net.room_of(&place));
            let Some(room) = named.or_else(|| ground.scene.room_at(&mut self.m, pos.to_array())).or((!self.rooms).then_some(ROOM)) else { continue };
            let heading = (-fx).atan2(fy);
            let (c, s) = (heading.cos(), heading.sin());
            let mat = [c, s, 0.0, -s, c, 0.0, 0.0, 0.0, 1.0, pos.x, pos.y, pos.z];
            let m = &mut self.m;
            let vid = self.vid;
            with_world(ground, self.rooms, |w| ctor::fn_004ebd00(m, w, car, room, mat, vid));
            // Engine running, automatic gearbox, pedals and steering set by the driver.
            m.set_i32(car + 0x2774, 1);
            m.set_i32(car + 0x2760, 1);
            m.set_i32(car + 0x1b24, 2);
            m.set_i16(car + 0x2704, 1);
            m.set_i16(car + 0x2706, 1);
            ht2_sim::gearbox::fn_004ff770(m, car, 1);
            ai::init_driver(m, car, true);
            // Traffic follows the vehicle ahead (`0x4d13e1`; other roles of the original differ).
            m.set_u32(car + 0x4078, 1);
            m.set_i16(car + 0x2746, REQUEST_DRIVE);
            self.traffic.push((car, ai::Driver::new(place)));
            taken.push(pos);
        }
    }

    /// Requests remain pending until the application's movie/menu layer handles them.
    pub fn pending_game_actions(&self) -> &[ht2_sim::game_message::Action] {
        &self.game_actions
    }
    pub fn rating_world(&self) -> Option<&ht2_sim::world::World> { self.ai_world.as_ref() }

    /// The computer vehicles, for drawing.
    pub fn traffic(&self) -> Vec<Pose> {
        self.traffic
            .iter()
            .enumerate()
            .map(|(k, (car, _))| {
                if self.ai_world.is_some() && self.slot_player.get(k).copied().flatten().is_none() {
                    // a free slot of the pool: out of sight
                    Pose { body: Mat4::IDENTITY, steer: 0.0, wheel_angle: [0.0; 8], wheel_drop: [0.0; 8], model: None, hidden: true }
                } else {
                    Pose { model: self.slot_model.get(k).cloned().flatten(), ..self.pose(*car) }
                }
            })
            .collect()
    }

    fn pose(&self, car: u32) -> Pose {
        let m = &self.m;
        let g = |i: u32| m.f32(car + 0x10 + 4 * i);
        Pose {
            body: Mat4::from_cols(
                Vec3::new(g(0), g(1), g(2)).extend(0.0),
                Vec3::new(g(3), g(4), g(5)).extend(0.0),
                Vec3::new(g(6), g(7), g(8)).extend(0.0),
                Vec3::new(g(9), g(10), g(11)).extend(1.0),
            ),
            steer: m.f32(car + 0x1a20),
            wheel_angle: core::array::from_fn(|k| m.f32(car + 0xe9c + 4 * k as u32)),
            wheel_drop: core::array::from_fn(|k| m.f32(car + 0xdd8 + 4 * k as u32) - 0.75 * m.f32(car + 0x1f9c + 4 * k as u32)),
            model: None,
            hidden: false,
        }
    }

    /// For diagnostics: speed, mode, lane offset and inputs of computer vehicle `k`.
    pub fn traffic_state(&self, k: usize) -> Option<String> {
        let (car, d) = self.traffic.get(k)?;
        let m = &self.m;
        Some(format!(
            "car{k}: pos={:6.1?} v={:5.1} gear={} mode={} lane={} flags={:#x} slots={:09b} lat={:5.2} steer={:5.2} thr={:.2} brk={:.2} road={} t={:.3}",
            [m.f32(car + 0x34), m.f32(car + 0x38), m.f32(car + 0x3c)],
            m.f32(car + 0xdc8),
            m.i32(car + 0x1c1c),
            m.u32(car + ai::MODE),
            m.i32(car + ai::LANE),
            m.u32(car + ai::FLAGS),
            m.u32(car + 0x4064),
            m.f64(car + ai::LATERAL),
            m.f32(car + ai::STEER_INPUT),
            m.f32(car + 0x270c),
            m.f32(car + 0x2710),
            d.place.road,
            d.place.t
        ))
    }

    /// The body transform (the original's matrix: rows are the body axes, then the origin).
    pub fn body(&self) -> Mat4 {
        let g = |i: u32| self.m.f32(CAR + 0x10 + 4 * i);
        Mat4::from_cols(
            Vec3::new(g(0), g(1), g(2)).extend(0.0),
            Vec3::new(g(3), g(4), g(5)).extend(0.0),
            Vec3::new(g(6), g(7), g(8)).extend(0.0),
            Vec3::new(g(9), g(10), g(11)).extend(1.0),
        )
    }
    /// Query from the current physical body, with an explicit scene wrapper
    /// owned by the caller. Full original scene-vehicle scheduling is pending.
    #[allow(dead_code)]
    pub fn bind_event_scene(&mut self,scene:&crate::event_scene::EventScene,vehicle:u32,root_name:&str)->Result<(),String> {
        scene.install(&mut self.m);scene.bind_vehicle(&mut self.m,vehicle,root_name)
    }
    #[allow(dead_code)]
    pub fn query_scene_events(&mut self,vehicle:u32,hooks:&mut impl ht2_sim::scene_events::EventHooks) {
        struct Query<'a,H>{pose:[f32;12],vehicle:u32,hooks:&'a mut H}
        impl<H> ht2_sim::ai_scene::ObstacleSourceHooks for Query<'_,H> {
            fn player_kind(&mut self,_:&mut Mem,_:u32)->i32{unreachable!("query does not ask player kind")}
            fn world_transform(&mut self,_:&mut Mem,body:u32)->[f32;12]{assert_eq!(body,self.vehicle+0x10);self.pose}
        }
        impl<H:ht2_sim::scene_events::EventHooks> ht2_sim::scene_events::EventHooks for Query<'_,H> {
            fn child(&mut self,m:&mut Mem,node:u32,index:i32)->u32{self.hooks.child(m,node,index)}
            fn contains(&mut self,m:&mut Mem,volume:u32,point:u32)->bool{self.hooks.contains(m,volume,point)}
            fn event(&mut self,m:&mut Mem,callback:u32,command:u32,user:u32){self.hooks.event(m,callback,command,user)}
        }
        let pose=std::array::from_fn(|i|self.m.f32(CAR+0x10+i as u32*4));
        ht2_sim::ai_scene::query_vehicle_events(&mut self.m,vehicle,&mut Query{pose,vehicle,hooks});
    }

    /// Deliver a traffic vehicle's scene events to its current AI-world owner.
    /// The caller supplies the installed scene wrapper, player identity and
    /// flags, and owns its command heap for the wrapper's entire lifetime.
    /// This is an explicit bridge, not yet the game's automatic scene pass.
    #[allow(dead_code)]
    pub fn update_traffic_scene_events(&mut self,slot:usize,vehicle:u32,player_id:u32,flags:u32,heap:&mut crate::event_heap::EventHeap)->bool {
        let Some(&(body,_))=self.traffic.get(slot) else{return false};
        let Some(owner)=self.slot_player.get(slot).copied().flatten() else{return false};
        let Some(player)=self.ai_world.as_mut().and_then(|world|world.players.get_mut(owner)) else{return false};
        if self.m.u32(vehicle+0x509c)!=player_id {return false;}
        struct Source{vehicle:u32,kind:i32,pose:[f32;12]}
        impl ht2_sim::ai_scene::ObstacleSourceHooks for Source {
            fn player_kind(&mut self,_:&mut Mem,vehicle:u32)->i32 {assert_eq!(vehicle,self.vehicle);self.kind}
            fn world_transform(&mut self,_:&mut Mem,body:u32)->[f32;12]{assert_eq!(body,self.vehicle+0x10);self.pose}
        }
        impl ht2_sim::ai_scene::SceneCommandHooks for Source {}
        let pose=std::array::from_fn(|i|self.m.f32(body+0x10+i as u32*4));
        let mut source=Source{vehicle,kind:player.kind as i32,pose};
        heap.update_player(&mut self.m,vehicle,player_id,player,flags,&mut source);true
    }

    pub fn pos(&self) -> Vec3 {
        let g = |i: u32| self.m.f32(CAR + 0x34 + 4 * i);
        Vec3::new(g(0), g(1), g(2))
    }

    /// Forward speed, m/s.
    pub fn speed(&self) -> f32 {
        self.m.f32(CAR + 0xdc8)
    }

    /// Uses the original physical speedometer source when the scene-only
    /// branches are not needed; current longitudinal speed is a stand-in for
    /// those branches until the complete scene vehicle is connected.
    pub fn dashboard_speed(&self)->f32 {
        ht2_sim::instruments::dashboard_physical_speed(&self.m,CAR).unwrap_or_else(||self.speed())
    }

    pub fn gear(&self) -> i32 {
        self.m.i32(CAR + 0x1c1c)
    }

    /// Engine speed, revolutions per second.
    pub fn engine_rev(&self) -> f32 {
        self.m.f32(CAR + 0x1c84)
    }

    pub fn fuel(&self) -> f32 {
        ts::value(&self.m, CAR + 0x3ef0)
    }

    /// Angle of the steered wheels, radians, positive to the left.
    pub fn steer_angle(&self) -> f32 {
        self.m.f32(CAR + 0x1a20)
    }
    /// Original normalized steering position used by the cabin wheel.
    pub fn steering_position(&self)->f32 {self.m.f32(CAR+0x29e0)}
    pub fn radar_equipped(&self)->bool {self.m.u32(CAR+0x5400)!=0}
    pub fn radar_lamp(&self)->u8 {self.radar_lamp}
    pub fn radar_sound(&self)->Option<f32> {self.radar_sound}

    /// Rotation angle of wheel `k`, radians.
    pub fn wheel_angle(&self, k: usize) -> f32 {
        self.m.f32(CAR + 0xe9c + 4 * k as u32)
    }

    /// How far wheel `k` hangs below its rest position, m: `+0xdd8` is the distance from the mount
    /// down to the wheel centre (0.75 of the travel when the vehicle is built). For drawing the
    /// wheels only; the original's wheel rendering is not ported.
    /// The id of the room the vehicle is in (`+0xf4`), 0 for none.
    pub fn room(&self) -> u32 {
        self.m.u32(CAR + 0xf4)
    }

    /// For diagnostics: the room whose road is right below the vehicle.
    pub fn room_below(&mut self, ground: &Ground) -> Option<u32> {
        let p = self.pos().to_array();
        ground.scene.room_at(&mut self.m, p)
    }

    /// Whether the scene graph is used for collision.
    pub fn uses_rooms(&self) -> bool {
        self.rooms
    }

    pub fn wheel_drop(&self, k: usize) -> f32 {
        self.m.f32(CAR + 0xdd8 + 4 * k as u32) - 0.75 * self.m.f32(CAR + 0x1f9c + 4 * k as u32)
    }

    /// Surface kind under each of the 4 wheels (1 = asphalt/clean road, 6 = loose dirt/grass).
    pub fn wheel_surfaces(&self) -> [u32; 4] {
        std::array::from_fn(|i| {
            let on_ground = self.m.i16(CAR + 0xf8 * i as u32 + 0x2b68) != 0;
            if !on_ground {
                return 0;
            }
            let surf_ptr = self.m.u32(CAR + 0xf8 * i as u32 + 0x2bd4);
            if surf_ptr == 0 {
                1
            } else {
                let kind = self.m.u32(surf_ptr + 4);
                if kind == 0 { 1 } else { kind }
            }
        })
    }
}
