//! World geometry, coordinates, block states, fluids, item stacks, and levels.

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::api::base::{identifier_java_class, Identifier, TagKey};
use crate::api::entity::Entity;
use crate::api::registry::{Block, BlockEntity, Item, SoundEvent};
use crate::error::FabricError;
use crate::jni_cache::{
    call_method_cached, call_static_method_cached, get_field_cached, get_static_field_cached,
    new_object_cached, CachedFieldId, CachedMethodId, CachedStaticFieldId, CachedStaticMethodId,
};
use crate::runtime::{JvmContext, McObject};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    pub fn as_str(self) -> &'static str {
        match self {
            Axis::X => "X",
            Axis::Y => "Y",
            Axis::Z => "Z",
        }
    }

    pub fn is_horizontal(self) -> bool {
        matches!(self, Axis::X | Axis::Z)
    }

    pub fn positive(self) -> Direction {
        match self {
            Axis::X => Direction::East,
            Axis::Y => Direction::Up,
            Axis::Z => Direction::South,
        }
    }

    pub fn negative(self) -> Direction {
        match self {
            Axis::X => Direction::West,
            Axis::Y => Direction::Down,
            Axis::Z => Direction::North,
        }
    }

    pub fn directions(self) -> [Direction; 2] {
        [self.positive(), self.negative()]
    }

    pub fn to_java<'local>(self, ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
        let cls = ctx.find_class("net/minecraft/core/Direction$Axis")?;
        let field = crate::mappings::remap_field(
            &mut ctx.env,
            "net/minecraft/core/Direction$Axis",
            self.as_str(),
            "Lnet/minecraft/core/Direction$Axis;",
        );
        let desc = crate::mappings::remap_descriptor(&mut ctx.env, "Lnet/minecraft/core/Direction$Axis;");
        let val = ctx.env.get_static_field(cls, &*field, &desc)?;
        Ok(val.l()?)
    }

    pub fn from_java<'a>(ctx: &mut JvmContext<'a>, obj: &JObject<'a>) -> Result<Self, FabricError> {
        let name = ctx.call_to_string(obj)?.to_lowercase();
        match name.as_str() {
            "x" => Ok(Axis::X),
            "y" => Ok(Axis::Y),
            "z" => Ok(Axis::Z),
            other => Err(FabricError::Mapping(format!("Unknown Direction$Axis: {other}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Direction {
    pub const ALL: [Direction; 6] = [
        Direction::Down,
        Direction::Up,
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ];

    pub const HORIZONTAL: [Direction; 4] = [
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Down => "DOWN",
            Direction::Up => "UP",
            Direction::North => "NORTH",
            Direction::South => "SOUTH",
            Direction::West => "WEST",
            Direction::East => "EAST",
        }
    }

    pub fn axis(self) -> Axis {
        match self {
            Direction::Down | Direction::Up => Axis::Y,
            Direction::North | Direction::South => Axis::Z,
            Direction::West | Direction::East => Axis::X,
        }
    }

    pub fn axis_direction_sign(self) -> i32 {
        match self {
            Direction::Up | Direction::South | Direction::East => 1,
            Direction::Down | Direction::North | Direction::West => -1,
        }
    }

    pub fn opposite(self) -> Direction {
        match self {
            Direction::Down => Direction::Up,
            Direction::Up => Direction::Down,
            Direction::North => Direction::South,
            Direction::South => Direction::North,
            Direction::West => Direction::East,
            Direction::East => Direction::West,
        }
    }

    pub fn step(self) -> (i32, i32, i32) {
        match self {
            Direction::Down => (0, -1, 0),
            Direction::Up => (0, 1, 0),
            Direction::North => (0, 0, -1),
            Direction::South => (0, 0, 1),
            Direction::West => (-1, 0, 0),
            Direction::East => (1, 0, 0),
        }
    }

    pub fn from_axis_and_direction(axis: Axis, positive: bool) -> Self {
        if positive {
            axis.positive()
        } else {
            axis.negative()
        }
    }

    pub fn clock_wise(self, axis: Axis) -> Direction {
        match (axis, self) {
            (Axis::X, Direction::Up) => Direction::South,
            (Axis::X, Direction::South) => Direction::Down,
            (Axis::X, Direction::Down) => Direction::North,
            (Axis::X, Direction::North) => Direction::Up,
            (Axis::Y, Direction::North) => Direction::East,
            (Axis::Y, Direction::East) => Direction::South,
            (Axis::Y, Direction::South) => Direction::West,
            (Axis::Y, Direction::West) => Direction::North,
            (Axis::Z, Direction::Up) => Direction::East,
            (Axis::Z, Direction::East) => Direction::Down,
            (Axis::Z, Direction::Down) => Direction::West,
            (Axis::Z, Direction::West) => Direction::Up,
            _ => self,
        }
    }

    pub fn to_java<'local>(self, ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
        let cls = ctx.find_class("net/minecraft/core/Direction")?;
        let field = crate::mappings::remap_field(
            &mut ctx.env,
            "net/minecraft/core/Direction",
            self.as_str(),
            "Lnet/minecraft/core/Direction;",
        );
        let desc = crate::mappings::remap_descriptor(&mut ctx.env, "Lnet/minecraft/core/Direction;");
        let val = ctx.env.get_static_field(cls, &*field, &desc)?;
        Ok(val.l()?)
    }

    pub fn from_java<'a>(ctx: &mut JvmContext<'a>, obj: &JObject<'a>) -> Result<Self, FabricError> {
        let name = ctx.call_to_string(obj)?.to_lowercase();
        match name.as_str() {
            "down" => Ok(Direction::Down),
            "up" => Ok(Direction::Up),
            "north" => Ok(Direction::North),
            "south" => Ok(Direction::South),
            "west" => Ok(Direction::West),
            "east" => Ok(Direction::East),
            other => Err(FabricError::Mapping(format!("Unknown Direction: {other}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionHand {
    MainHand,
    OffHand,
}

impl InteractionHand {
    pub fn to_java<'local>(self, ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
        let field_named = match self {
            InteractionHand::MainHand => "MAIN_HAND",
            InteractionHand::OffHand => "OFF_HAND",
        };
        let cls = ctx.find_class("net/minecraft/world/InteractionHand")?;
        let field = crate::mappings::remap_field(
            &mut ctx.env,
            "net/minecraft/world/InteractionHand",
            field_named,
            "Lnet/minecraft/world/InteractionHand;",
        );
        let desc = crate::mappings::remap_descriptor(&mut ctx.env, "Lnet/minecraft/world/InteractionHand;");
        Ok(ctx.env.get_static_field(cls, &*field, &desc)?.l()?)
    }

    pub fn from_java<'a>(ctx: &mut JvmContext<'a>, obj: &JObject<'a>) -> Result<Self, FabricError> {
        let s = ctx.call_to_string(obj)?;
        if s.eq_ignore_ascii_case("MAIN_HAND") {
            Ok(InteractionHand::MainHand)
        } else {
            Ok(InteractionHand::OffHand)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionResult {
    Success,
    SuccessServer,
    Consume,
    Pass,
    TryWithEmptyHand,
    Fail,
}

impl InteractionResult {
    pub fn to_java<'local>(
        self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let field = match self {
            InteractionResult::Success => "SUCCESS",
            InteractionResult::SuccessServer => "SUCCESS_SERVER",
            InteractionResult::Consume => "CONSUME",
            InteractionResult::Pass => "PASS",
            InteractionResult::TryWithEmptyHand => "TRY_WITH_EMPTY_HAND",
            InteractionResult::Fail => "FAIL",
        };
        let cls = ctx.find_class("net/minecraft/world/InteractionResult")?;
        for desc in [
            "Lnet/minecraft/world/InteractionResult$Success;",
            "Lnet/minecraft/world/InteractionResult$Fail;",
            "Lnet/minecraft/world/InteractionResult$Pass;",
            "Lnet/minecraft/world/InteractionResult$TryEmptyHandInteraction;",
            "Lnet/minecraft/world/InteractionResult;",
        ] {
            let mapped_field = crate::mappings::remap_field(
                &mut ctx.env,
                "net/minecraft/world/InteractionResult",
                field,
                desc,
            );
            let mapped_desc = crate::mappings::remap_descriptor(&mut ctx.env, desc);
            if let Ok(val) = ctx.env.get_static_field(&cls, &*mapped_field, &mapped_desc) {
                return Ok(val.l()?);
            }
            crate::mappings::debug_log_and_clear_exception(
                &mut ctx.env,
                "InteractionResult::to_java",
            );
        }
        Err(FabricError::Mapping(format!(
            "Failed to resolve InteractionResult.{field}"
        )))
    }
}

fn read_vec3<'local>(
    ctx: &mut JvmContext<'local>,
    vec: &JObject<'local>,
) -> Result<(f64, f64, f64), FabricError> {
    static FX: OnceLock<CachedFieldId> = OnceLock::new();
    static FY: OnceLock<CachedFieldId> = OnceLock::new();
    static FZ: OnceLock<CachedFieldId> = OnceLock::new();
    let x = get_field_cached(&FX, &mut ctx.env, vec, "net/minecraft/world/phys/Vec3", "x", "D")?.d()?;
    let y = get_field_cached(&FY, &mut ctx.env, vec, "net/minecraft/world/phys/Vec3", "y", "D")?.d()?;
    let z = get_field_cached(&FZ, &mut ctx.env, vec, "net/minecraft/world/phys/Vec3", "z", "D")?.d()?;
    Ok((x, y, z))
}

/// Wrapper for `net.minecraft.core.BlockPos`.
#[repr(transparent)]
#[derive(Debug)]
pub struct BlockPos<'local>(JObject<'local>);

impl<'local> BlockPos<'local> {
    pub fn new(ctx: &mut JvmContext<'local>, x: i32, y: i32, z: i32) -> Result<Self, FabricError> {
        static CTOR_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = new_object_cached(
            &CTOR_ID,
            &mut ctx.env,
            "net/minecraft/core/BlockPos",
            "(III)V",
            &[JValue::Int(x), JValue::Int(y), JValue::Int(z)],
        )?;
        Ok(Self(obj))
    }

    pub fn coords(&self, ctx: &mut JvmContext<'local>) -> Result<(i32, i32, i32), FabricError> {
        Ok((self.x(ctx)?, self.y(ctx)?, self.z(ctx)?))
    }

    pub fn offset(
        &self,
        ctx: &mut JvmContext<'local>,
        dx: i32,
        dy: i32,
        dz: i32,
    ) -> Result<Self, FabricError> {
        let (x, y, z) = self.coords(ctx)?;
        Self::new(ctx, x + dx, y + dy, z + dz)
    }

    pub fn relative(
        &self,
        ctx: &mut JvmContext<'local>,
        dir: Direction,
        dist: i32,
    ) -> Result<Self, FabricError> {
        let (sx, sy, sz) = dir.step();
        self.offset(ctx, sx * dist, sy * dist, sz * dist)
    }

    pub fn x(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static GET_X: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &GET_X,
            &mut ctx.env,
            &self.0,
            "net/minecraft/core/Vec3i",
            "getX",
            "()I",
            &[],
        )?
        .i()?)
    }

    pub fn y(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static GET_Y: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &GET_Y,
            &mut ctx.env,
            &self.0,
            "net/minecraft/core/Vec3i",
            "getY",
            "()I",
            &[],
        )?
        .i()?)
    }

    pub fn z(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static GET_Z: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &GET_Z,
            &mut ctx.env,
            &self.0,
            "net/minecraft/core/Vec3i",
            "getZ",
            "()I",
            &[],
        )?
        .i()?)
    }
}

impl<'local> AsRef<JObject<'local>> for BlockPos<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for BlockPos<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/core/BlockPos";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Static getters for `net.minecraft.world.level.block.state.properties.BlockStateProperties`.
pub struct BlockStateProperties;

impl BlockStateProperties {
    fn get_prop<'local>(
        ctx: &mut JvmContext<'local>,
        field: &str,
        desc: &str,
    ) -> Result<JObject<'local>, FabricError> {
        let cls = ctx.find_class("net/minecraft/world/level/block/state/properties/BlockStateProperties")?;
        let mf = crate::mappings::remap_field(
            &mut ctx.env,
            "net/minecraft/world/level/block/state/properties/BlockStateProperties",
            field,
            desc,
        );
        let md = crate::mappings::remap_descriptor(&mut ctx.env, desc);
        Ok(ctx.env.get_static_field(cls, &*mf, &md)?.l()?)
    }

    pub fn waterlogged<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
        Self::get_prop(
            ctx,
            "WATERLOGGED",
            "Lnet/minecraft/world/level/block/state/properties/BooleanProperty;",
        )
    }

    pub fn axis<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
        Self::get_prop(
            ctx,
            "AXIS",
            "Lnet/minecraft/world/level/block/state/properties/EnumProperty;",
        )
    }

    pub fn horizontal_axis<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
        Self::get_prop(
            ctx,
            "HORIZONTAL_AXIS",
            "Lnet/minecraft/world/level/block/state/properties/EnumProperty;",
        )
    }

    pub fn facing<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
        Self::get_prop(
            ctx,
            "FACING",
            "Lnet/minecraft/world/level/block/state/properties/EnumProperty;",
        )
    }

    pub fn horizontal_facing<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        Self::get_prop(
            ctx,
            "HORIZONTAL_FACING",
            "Lnet/minecraft/world/level/block/state/properties/EnumProperty;",
        )
    }
}

pub struct StateDefinitionBuilder;

impl StateDefinitionBuilder {
    pub fn add_properties<'local>(
        ctx: &mut JvmContext<'local>,
        builder: &JObject<'local>,
        props: &[&JObject<'local>],
    ) -> Result<(), FabricError> {
        let prop_cls =
            ctx.find_class("net/minecraft/world/level/block/state/properties/Property")?;
        let arr = ctx
            .env
            .new_object_array(props.len() as i32, prop_cls, JObject::null())?;
        for (i, p) in props.iter().enumerate() {
            ctx.env.set_object_array_element(&arr, i as i32, p)?;
        }
        let arr_obj: JObject = arr.into();
        static ADD_MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &ADD_MID,
            &mut ctx.env,
            builder,
            "net/minecraft/world/level/block/state/StateDefinition$Builder",
            "add",
            "([Lnet/minecraft/world/level/block/state/properties/Property;)Lnet/minecraft/world/level/block/state/StateDefinition$Builder;",
            &[JValue::Object(&arr_obj)],
        )?;
        Ok(())
    }
}

/// Wrapper for `net.minecraft.world.level.material.FluidState`.
#[repr(transparent)]
#[derive(Debug)]
pub struct FluidState<'local>(pub JObject<'local>);

impl<'local> FluidState<'local> {
    pub fn is_empty(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/material/FluidState",
            "isEmpty",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn is_source(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/material/FluidState",
            "isSource",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn is_water(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static GET_TYPE: OnceLock<CachedMethodId> = OnceLock::new();
        let ftype = call_method_cached(
            &GET_TYPE,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/material/FluidState",
            "getType",
            "()Lnet/minecraft/world/level/material/Fluid;",
            &[],
        )?
        .l()?;
        let fluids_cls = ctx.find_class("net/minecraft/world/level/material/Fluids")?;
        let water = ctx
            .env
            .get_static_field(&fluids_cls, "WATER", "Lnet/minecraft/world/level/material/FlowingFluid;")?
            .l()?;
        let flowing = ctx
            .env
            .get_static_field(&fluids_cls, "FLOWING_WATER", "Lnet/minecraft/world/level/material/FlowingFluid;")?
            .l()?;
        Ok(ctx.env.is_same_object(&ftype, &water)? || ctx.env.is_same_object(&ftype, &flowing)?)
    }

    pub fn is_still_water(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static GET_TYPE: OnceLock<CachedMethodId> = OnceLock::new();
        let ftype = call_method_cached(
            &GET_TYPE,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/material/FluidState",
            "getType",
            "()Lnet/minecraft/world/level/material/Fluid;",
            &[],
        )?
        .l()?;
        let fluids_cls = ctx.find_class("net/minecraft/world/level/material/Fluids")?;
        let water = ctx
            .env
            .get_static_field(&fluids_cls, "WATER", "Lnet/minecraft/world/level/material/FlowingFluid;")?
            .l()?;
        Ok(ctx.env.is_same_object(&ftype, &water)?)
    }

    pub fn get_flow(
        &self,
        ctx: &mut JvmContext<'local>,
        level: &Level<'local>,
        pos: &BlockPos<'local>,
    ) -> Result<(f64, f64, f64), FabricError> {
        static GET_FLOW: OnceLock<CachedMethodId> = OnceLock::new();
        let vec = call_method_cached(
            &GET_FLOW,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/material/FluidState",
            "getFlow",
            "(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;)Lnet/minecraft/world/phys/Vec3;",
            &[JValue::Object(level.as_jobject()), JValue::Object(pos.as_jobject())],
        )?
        .l()?;
        read_vec3(ctx, &vec)
    }
}

/// Wrapper for `net.minecraft.world.level.block.state.BlockState`.
#[repr(transparent)]
#[derive(Debug)]
pub struct BlockState<'local>(JObject<'local>);

impl<'local> BlockState<'local> {
    pub fn into_jobject(self) -> JObject<'local> {
        self.0
    }

    pub fn clone_ref(&self, ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        Ok(Self(ctx.env.new_local_ref(&self.0)?))
    }

    pub fn is_air(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static IS_AIR: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &IS_AIR,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase",
            "isAir",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn get_block(&self, ctx: &mut JvmContext<'local>) -> Result<Block<'local>, FabricError> {
        static GET_BLOCK: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &GET_BLOCK,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase",
            "getBlock",
            "()Lnet/minecraft/world/level/block/Block;",
            &[],
        )?;
        Ok(Block(val.l()?))
    }

    pub fn is_block(
        &self,
        ctx: &mut JvmContext<'local>,
        block: &Block<'local>,
    ) -> Result<bool, FabricError> {
        let b = self.get_block(ctx)?;
        Ok(ctx.env.is_same_object(b.as_jobject(), block.as_jobject())?)
    }

    pub fn has_property(
        &self,
        ctx: &mut JvmContext<'local>,
        prop: &JObject<'local>,
    ) -> Result<bool, FabricError> {
        static HAS_PROP: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &HAS_PROP,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/block/state/StateHolder",
            "hasProperty",
            "(Lnet/minecraft/world/level/block/state/properties/Property;)Z",
            &[JValue::Object(prop)],
        )?
        .z()?)
    }

    pub fn get_value_obj(
        &self,
        ctx: &mut JvmContext<'local>,
        prop: &JObject<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        static GET_VAL: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &GET_VAL,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/block/state/StateHolder",
            "getValue",
            "(Lnet/minecraft/world/level/block/state/properties/Property;)Ljava/lang/Comparable;",
            &[JValue::Object(prop)],
        )?
        .l()?)
    }

    pub fn set_value_obj(
        &self,
        ctx: &mut JvmContext<'local>,
        prop: &JObject<'local>,
        value: &JObject<'local>,
    ) -> Result<Self, FabricError> {
        static SET_VAL: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &SET_VAL,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/block/state/StateHolder",
            "setValue",
            "(Lnet/minecraft/world/level/block/state/properties/Property;Ljava/lang/Comparable;)Ljava/lang/Object;",
            &[JValue::Object(prop), JValue::Object(value)],
        )?
        .l()?;
        Ok(Self(obj))
    }

    pub fn can_be_replaced(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static CAN_REPLACE: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &CAN_REPLACE,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase",
            "canBeReplaced",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn get_axis(&self, ctx: &mut JvmContext<'local>) -> Result<Axis, FabricError> {
        let prop = BlockStateProperties::axis(ctx)?;
        let val = self.get_value_obj(ctx, &prop)?;
        Axis::from_java(ctx, &val)
    }

    pub fn set_axis(&self, ctx: &mut JvmContext<'local>, axis: Axis) -> Result<Self, FabricError> {
        let prop = BlockStateProperties::axis(ctx)?;
        let val = axis.to_java(ctx)?;
        self.set_value_obj(ctx, &prop, &val)
    }

    pub fn get_facing(&self, ctx: &mut JvmContext<'local>) -> Result<Direction, FabricError> {
        let prop = BlockStateProperties::facing(ctx)?;
        let val = self.get_value_obj(ctx, &prop)?;
        Direction::from_java(ctx, &val)
    }

    pub fn set_facing(&self, ctx: &mut JvmContext<'local>, dir: Direction) -> Result<Self, FabricError> {
        let prop = BlockStateProperties::facing(ctx)?;
        let val = dir.to_java(ctx)?;
        self.set_value_obj(ctx, &prop, &val)
    }

    pub fn get_horizontal_facing(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<Direction, FabricError> {
        let prop = BlockStateProperties::horizontal_facing(ctx)?;
        let val = self.get_value_obj(ctx, &prop)?;
        Direction::from_java(ctx, &val)
    }

    pub fn set_horizontal_facing(
        &self,
        ctx: &mut JvmContext<'local>,
        dir: Direction,
    ) -> Result<Self, FabricError> {
        let prop = BlockStateProperties::horizontal_facing(ctx)?;
        let val = dir.to_java(ctx)?;
        self.set_value_obj(ctx, &prop, &val)
    }

    pub fn get_waterlogged(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        let prop = BlockStateProperties::waterlogged(ctx)?;
        let val = self.get_value_obj(ctx, &prop)?;
        crate::api::base::unbox_bool(ctx, &val)
    }

    pub fn set_waterlogged(
        &self,
        ctx: &mut JvmContext<'local>,
        waterlogged: bool,
    ) -> Result<Self, FabricError> {
        let prop = BlockStateProperties::waterlogged(ctx)?;
        let val = crate::api::base::box_bool(ctx, waterlogged)?;
        self.set_value_obj(ctx, &prop, &val)
    }

    pub fn get_fluid_state(&self, ctx: &mut JvmContext<'local>) -> Result<FluidState<'local>, FabricError> {
        static GET_FS: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &GET_FS,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase",
            "getFluidState",
            "()Lnet/minecraft/world/level/material/FluidState;",
            &[],
        )?
        .l()?;
        Ok(FluidState(obj))
    }

    pub fn is_in_block_tag(
        &self,
        ctx: &mut JvmContext<'local>,
        tag_id: &Identifier,
    ) -> Result<bool, FabricError> {
        let reg_key = crate::api::registry::BuiltInRegistries::key(ctx, "BLOCK")?;
        let tag = TagKey::create(ctx, &reg_key, tag_id)?;
        static IS_TAG: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &IS_TAG,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase",
            "is",
            "(Lnet/minecraft/tags/TagKey;)Z",
            &[JValue::Object(tag.as_jobject())],
        )?
        .z()?)
    }

    pub fn get_bubble_drag_down(&self, ctx: &mut JvmContext<'local>) -> Result<Option<bool>, FabricError> {
        let cls = ctx.find_class("net/minecraft/world/level/block/Blocks")?;
        let bubble = ctx
            .env
            .get_static_field(&cls, "BUBBLE_COLUMN", "Lnet/minecraft/world/level/block/Block;")?
            .l()?;
        let cur = self.get_block(ctx)?;
        if !ctx.env.is_same_object(cur.as_jobject(), &bubble)? {
            return Ok(None);
        }
        let bcol_cls = ctx.find_class("net/minecraft/world/level/block/BubbleColumnBlock")?;
        let prop = ctx
            .env
            .get_static_field(
                &bcol_cls,
                "DRAG_DOWN",
                "Lnet/minecraft/world/level/block/state/properties/BooleanProperty;",
            )?
            .l()?;
        let val = self.get_value_obj(ctx, &prop)?;
        Ok(Some(crate::api::base::unbox_bool(ctx, &val)?))
    }
}

impl<'local> AsRef<JObject<'local>> for BlockState<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for BlockState<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/level/block/state/BlockState";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.minecraft.world.item.ItemStack`.
#[repr(transparent)]
#[derive(Debug)]
pub struct ItemStack<'local>(JObject<'local>);

impl<'local> ItemStack<'local> {
    pub fn into_jobject(self) -> JObject<'local> {
        self.0
    }

    pub fn new(
        ctx: &mut JvmContext<'local>,
        item: &Item<'local>,
        count: i32,
    ) -> Result<Self, FabricError> {
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/world/item/ItemStack",
            "(Lnet/minecraft/world/level/ItemLike;I)V",
            &[JValue::Object(item.as_jobject()), JValue::Int(count)],
        )?;
        Ok(Self(obj))
    }

    pub fn empty(ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static EMPTY_ID: OnceLock<CachedStaticFieldId> = OnceLock::new();
        let val = get_static_field_cached(
            &EMPTY_ID,
            &mut ctx.env,
            "net/minecraft/world/item/ItemStack",
            "EMPTY",
            "Lnet/minecraft/world/item/ItemStack;",
        )?;
        Ok(Self(val.l()?))
    }

    pub fn is_empty(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        if self.0.is_null() {
            return Ok(true);
        }
        static IS_EMPTY: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &IS_EMPTY,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "isEmpty",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn copy(&self, ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static COPY: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &COPY,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "copy",
            "()Lnet/minecraft/world/item/ItemStack;",
            &[],
        )?
        .l()?;
        Ok(Self(obj))
    }

    pub fn copy_with_count(
        &self,
        ctx: &mut JvmContext<'local>,
        count: i32,
    ) -> Result<Self, FabricError> {
        static COPY_WC: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &COPY_WC,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "copyWithCount",
            "(I)Lnet/minecraft/world/item/ItemStack;",
            &[JValue::Int(count)],
        )?
        .l()?;
        Ok(Self(obj))
    }

    pub fn split(&self, ctx: &mut JvmContext<'local>, amount: i32) -> Result<Self, FabricError> {
        static SPLIT: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &SPLIT,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "split",
            "(I)Lnet/minecraft/world/item/ItemStack;",
            &[JValue::Int(amount)],
        )?
        .l()?;
        Ok(Self(obj))
    }

    pub fn shrink(&self, ctx: &mut JvmContext<'local>, amount: i32) -> Result<(), FabricError> {
        static SHRINK: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SHRINK,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "shrink",
            "(I)V",
            &[JValue::Int(amount)],
        )?;
        Ok(())
    }

    pub fn grow(&self, ctx: &mut JvmContext<'local>, amount: i32) -> Result<(), FabricError> {
        static GROW: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &GROW,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "grow",
            "(I)V",
            &[JValue::Int(amount)],
        )?;
        Ok(())
    }

    pub fn get_count(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static GET_COUNT: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &GET_COUNT,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "getCount",
            "()I",
            &[],
        )?
        .i()?)
    }

    pub fn set_count(&self, ctx: &mut JvmContext<'local>, count: i32) -> Result<(), FabricError> {
        static SET_COUNT: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SET_COUNT,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "setCount",
            "(I)V",
            &[JValue::Int(count)],
        )?;
        Ok(())
    }

    pub fn get_max_stack_size(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static MAX_SS: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MAX_SS,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "getMaxStackSize",
            "()I",
            &[],
        )?
        .i()?)
    }

    pub fn get_item(&self, ctx: &mut JvmContext<'local>) -> Result<Item<'local>, FabricError> {
        static GET_ITEM: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &GET_ITEM,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "getItem",
            "()Lnet/minecraft/world/item/Item;",
            &[],
        )?;
        Ok(Item(val.l()?))
    }

    pub fn is_same_item_same_components(
        ctx: &mut JvmContext<'local>,
        a: &ItemStack<'local>,
        b: &ItemStack<'local>,
    ) -> Result<bool, FabricError> {
        static HAS_COMPONENTS_FN: OnceLock<bool> = OnceLock::new();
        static SAME_COMPONENTS: OnceLock<CachedStaticMethodId> = OnceLock::new();
        static SAME_TAGS: OnceLock<CachedStaticMethodId> = OnceLock::new();
        const DESC: &str = "(Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/item/ItemStack;)Z";
        let use_components = crate::jni_cache::has_static_method_cached(
            &HAS_COMPONENTS_FN,
            &mut ctx.env,
            "net/minecraft/world/item/ItemStack",
            "isSameItemSameComponents",
            DESC,
        );
        let (cell, name) = if use_components {
            (&SAME_COMPONENTS, "isSameItemSameComponents")
        } else {
            (&SAME_TAGS, "isSameItemSameTags")
        };
        Ok(call_static_method_cached(
            cell,
            &mut ctx.env,
            "net/minecraft/world/item/ItemStack",
            name,
            DESC,
            &[JValue::Object(&a.0), JValue::Object(&b.0)],
        )?
        .z()?)
    }

    pub fn is_in_tag(
        &self,
        ctx: &mut JvmContext<'local>,
        tag_id: &Identifier,
    ) -> Result<bool, FabricError> {
        let reg_key = crate::api::registry::BuiltInRegistries::key(ctx, "ITEM")?;
        let tag = TagKey::create(ctx, &reg_key, tag_id)?;
        static IS_TAG: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &IS_TAG,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/ItemStack",
            "is",
            "(Lnet/minecraft/tags/TagKey;)Z",
            &[JValue::Object(tag.as_jobject())],
        )?
        .z()?)
    }

    pub fn item_id(&self, ctx: &mut JvmContext<'local>) -> Result<Identifier, FabricError> {
        let item = self.get_item(ctx)?;
        let reg = crate::api::registry::BuiltInRegistries::item(ctx)?;
        reg.get_block_key(ctx, item.as_jobject())
    }
}

impl<'local> AsRef<JObject<'local>> for ItemStack<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for ItemStack<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/item/ItemStack";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.minecraft.world.entity.item.ItemEntity`.
#[repr(transparent)]
#[derive(Debug)]
pub struct ItemEntity<'local>(pub JObject<'local>);

impl<'local> ItemEntity<'local> {
    pub fn spawn_in_level(
        ctx: &mut JvmContext<'local>,
        level: &Level<'local>,
        x: f64,
        y: f64,
        z: f64,
        stack: &ItemStack<'local>,
        vx: f64,
        vy: f64,
        vz: f64,
    ) -> Result<Self, FabricError> {
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/world/entity/item/ItemEntity",
            "(Lnet/minecraft/world/level/Level;DDDLnet/minecraft/world/item/ItemStack;DDD)V",
            &[
                JValue::Object(level.as_jobject()),
                JValue::Double(x),
                JValue::Double(y),
                JValue::Double(z),
                JValue::Object(stack.as_jobject()),
                JValue::Double(vx),
                JValue::Double(vy),
                JValue::Double(vz),
            ],
        )?;
        static PICKUP_DELAY: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &PICKUP_DELAY,
            &mut ctx.env,
            &obj,
            "net/minecraft/world/entity/item/ItemEntity",
            "setDefaultPickUpDelay",
            "()V",
            &[],
        )?;
        static ADD_ENTITY: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &ADD_ENTITY,
            &mut ctx.env,
            level.as_jobject(),
            "net/minecraft/world/level/Level",
            "addFreshEntity",
            "(Lnet/minecraft/world/entity/Entity;)Z",
            &[JValue::Object(&obj)],
        )?;
        Ok(Self(obj))
    }

    pub fn get_item(&self, ctx: &mut JvmContext<'local>) -> Result<ItemStack<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/item/ItemEntity",
            "getItem",
            "()Lnet/minecraft/world/item/ItemStack;",
            &[],
        )?
        .l()?;
        Ok(ItemStack::from_jobject(obj))
    }

    pub fn set_item(
        &self,
        ctx: &mut JvmContext<'local>,
        stack: &ItemStack<'local>,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/item/ItemEntity",
            "setItem",
            "(Lnet/minecraft/world/item/ItemStack;)V",
            &[JValue::Object(stack.as_jobject())],
        )?;
        Ok(())
    }

    pub fn is_alive(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/Entity",
            "isAlive",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn on_ground(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/Entity",
            "onGround",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn discard(&self, ctx: &mut JvmContext<'local>) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/Entity",
            "discard",
            "()V",
            &[],
        )?;
        Ok(())
    }

    pub fn position(&self, ctx: &mut JvmContext<'local>) -> Result<(f64, f64, f64), FabricError> {
        let e = ctx.borrow::<Entity>(&self.0);
        Ok((e.get_x(ctx)?, e.get_y(ctx)?, e.get_z(ctx)?))
    }
}

/// Wrapper for `net.minecraft.world.level.Level`.
#[repr(transparent)]
#[derive(Debug)]
pub struct Level<'local>(pub(crate) JObject<'local>);

impl<'local> Level<'local> {
    pub fn get_block_state(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
    ) -> Result<BlockState<'local>, FabricError> {
        static GET_BS: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &GET_BS,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "getBlockState",
            "(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/world/level/block/state/BlockState;",
            &[JValue::Object(pos.as_jobject())],
        )?;
        Ok(BlockState(val.l()?))
    }

    pub fn get_fluid_state(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
    ) -> Result<FluidState<'local>, FabricError> {
        static GET_FS: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &GET_FS,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "getFluidState",
            "(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/world/level/material/FluidState;",
            &[JValue::Object(pos.as_jobject())],
        )?;
        Ok(FluidState(val.l()?))
    }

    pub fn set_block(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
        state: &BlockState<'local>,
        flags: i32,
    ) -> Result<bool, FabricError> {
        static SET_BLOCK: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &SET_BLOCK,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "setBlock",
            "(Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/state/BlockState;I)Z",
            &[
                JValue::Object(pos.as_jobject()),
                JValue::Object(state.as_jobject()),
                JValue::Int(flags),
            ],
        )?
        .z()?)
    }

    pub fn set_block_and_update(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
        state: &BlockState<'local>,
    ) -> Result<bool, FabricError> {
        self.set_block(ctx, pos, state, 3)
    }

    pub fn send_block_updated(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
        old_state: &BlockState<'local>,
        new_state: &BlockState<'local>,
        flags: i32,
    ) -> Result<(), FabricError> {
        static SEND_UPD: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SEND_UPD,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "sendBlockUpdated",
            "(Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/block/state/BlockState;I)V",
            &[
                JValue::Object(pos.as_jobject()),
                JValue::Object(old_state.as_jobject()),
                JValue::Object(new_state.as_jobject()),
                JValue::Int(flags),
            ],
        )?;
        Ok(())
    }

    pub fn get_block_entity(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
    ) -> Result<Option<BlockEntity<'local>>, FabricError> {
        static GET_BE: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &GET_BE,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "getBlockEntity",
            "(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/world/level/block/entity/BlockEntity;",
            &[JValue::Object(pos.as_jobject())],
        )?
        .l()?;
        if obj.is_null() {
            Ok(None)
        } else {
            Ok(Some(BlockEntity::from_jobject(obj)))
        }
    }

    pub fn schedule_tick(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
        block: &Block<'local>,
        delay: i32,
    ) -> Result<(), FabricError> {
        static HAS_SCHED_ACCESS: OnceLock<bool> = OnceLock::new();
        static SCHED: OnceLock<CachedMethodId> = OnceLock::new();
        let owner = if *HAS_SCHED_ACCESS
            .get_or_init(|| ctx.has_class("net/minecraft/world/level/ScheduledTickAccess"))
        {
            "net/minecraft/world/level/ScheduledTickAccess"
        } else {
            "net/minecraft/world/level/LevelAccessor"
        };
        call_method_cached(
            &SCHED,
            &mut ctx.env,
            &self.0,
            owner,
            "scheduleTick",
            "(Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/Block;I)V",
            &[
                JValue::Object(pos.as_jobject()),
                JValue::Object(block.as_jobject()),
                JValue::Int(delay),
            ],
        )?;
        Ok(())
    }

    pub fn get_game_time(&self, ctx: &mut JvmContext<'local>) -> Result<i64, FabricError> {
        static GT: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &GT,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "getGameTime",
            "()J",
            &[],
        )?
        .j()?)
    }

    pub fn is_client_side(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static IS_CLIENT: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &IS_CLIENT,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "isClientSide",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn destroy_block(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
        drop_items: bool,
    ) -> Result<bool, FabricError> {
        static DESTROY: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &DESTROY,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "destroyBlock",
            "(Lnet/minecraft/core/BlockPos;Z)Z",
            &[
                JValue::Object(pos.as_jobject()),
                JValue::Bool(u8::from(drop_items)),
            ],
        )?
        .z()?)
    }

    pub fn play_sound_blocks(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
        sound: &SoundEvent<'local>,
        volume: f32,
        pitch: f32,
    ) -> Result<(), FabricError> {
        let src_cls = ctx.find_class("net/minecraft/sounds/SoundSource")?;
        let blocks_src = ctx
            .env
            .get_static_field(&src_cls, "BLOCKS", "Lnet/minecraft/sounds/SoundSource;")?
            .l()?;
        static PLAY: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &PLAY,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "playSound",
            "(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/core/BlockPos;Lnet/minecraft/sounds/SoundEvent;Lnet/minecraft/sounds/SoundSource;FF)V",
            &[
                JValue::Object(&JObject::null()),
                JValue::Object(pos.as_jobject()),
                JValue::Object(sound.as_jobject()),
                JValue::Object(&blocks_src),
                JValue::Float(volume),
                JValue::Float(pitch),
            ],
        )?;
        Ok(())
    }

    pub fn add_simple_particle(
        &self,
        ctx: &mut JvmContext<'local>,
        particle_field: &str,
        x: f64,
        y: f64,
        z: f64,
        vx: f64,
        vy: f64,
        vz: f64,
    ) -> Result<(), FabricError> {
        let pt_cls = ctx.find_class("net/minecraft/core/particles/ParticleTypes")?;
        let ptype = ctx
            .env
            .get_static_field(
                &pt_cls,
                particle_field,
                "Lnet/minecraft/core/particles/SimpleParticleType;",
            )?
            .l()?;
        static ADD_P: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &ADD_P,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "addParticle",
            "(Lnet/minecraft/core/particles/ParticleOptions;DDDDDD)V",
            &[
                JValue::Object(&ptype),
                JValue::Double(x),
                JValue::Double(y),
                JValue::Double(z),
                JValue::Double(vx),
                JValue::Double(vy),
                JValue::Double(vz),
            ],
        )?;
        Ok(())
    }

    pub fn add_item_particle(
        &self,
        ctx: &mut JvmContext<'local>,
        item: &Item<'local>,
        x: f64,
        y: f64,
        z: f64,
        vx: f64,
        vy: f64,
        vz: f64,
    ) -> Result<(), FabricError> {
        let pt_cls = ctx.find_class("net/minecraft/core/particles/ParticleTypes")?;
        let item_pt = ctx
            .env
            .get_static_field(
                &pt_cls,
                "ITEM",
                "Lnet/minecraft/core/particles/ParticleType;",
            )?
            .l()?;
        static IPO_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let opt = new_object_cached(
            &IPO_CTOR,
            &mut ctx.env,
            "net/minecraft/core/particles/ItemParticleOption",
            "(Lnet/minecraft/core/particles/ParticleType;Lnet/minecraft/world/item/Item;)V",
            &[JValue::Object(&item_pt), JValue::Object(item.as_jobject())],
        )?;
        static ADD_P: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &ADD_P,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "addParticle",
            "(Lnet/minecraft/core/particles/ParticleOptions;DDDDDD)V",
            &[
                JValue::Object(&opt),
                JValue::Double(x),
                JValue::Double(y),
                JValue::Double(z),
                JValue::Double(vx),
                JValue::Double(vy),
                JValue::Double(vz),
            ],
        )?;
        Ok(())
    }

    pub fn drop_item_stack(
        &self,
        ctx: &mut JvmContext<'local>,
        x: f64,
        y: f64,
        z: f64,
        stack: &ItemStack<'local>,
    ) -> Result<(), FabricError> {
        if stack.is_empty(ctx)? {
            return Ok(());
        }
        static DROP: OnceLock<CachedStaticMethodId> = OnceLock::new();
        call_static_method_cached(
            &DROP,
            &mut ctx.env,
            "net/minecraft/world/Containers",
            "dropItemStack",
            "(Lnet/minecraft/world/level/Level;DDDLnet/minecraft/world/item/ItemStack;)V",
            &[
                JValue::Object(&self.0),
                JValue::Double(x),
                JValue::Double(y),
                JValue::Double(z),
                JValue::Object(stack.as_jobject()),
            ],
        )?;
        Ok(())
    }

    fn query_entities_in_aabb_list(
        &self,
        ctx: &mut JvmContext<'local>,
        min: (f64, f64, f64),
        max: (f64, f64, f64),
    ) -> Result<(JObject<'local>, i32), FabricError> {
        static AABB_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let aabb = new_object_cached(
            &AABB_CTOR,
            &mut ctx.env,
            "net/minecraft/world/phys/AABB",
            "(DDDDDD)V",
            &[
                JValue::Double(min.0),
                JValue::Double(min.1),
                JValue::Double(min.2),
                JValue::Double(max.0),
                JValue::Double(max.1),
                JValue::Double(max.2),
            ],
        )?;
        static GET_ENTS: OnceLock<CachedMethodId> = OnceLock::new();
        let list = call_method_cached(
            &GET_ENTS,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/EntityGetter",
            "getEntities",
            "(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/world/phys/AABB;)Ljava/util/List;",
            &[JValue::Object(&JObject::null()), JValue::Object(&aabb)],
        )?
        .l()?;
        static SIZE_MID: OnceLock<CachedMethodId> = OnceLock::new();
        let size =
            call_method_cached(&SIZE_MID, &mut ctx.env, &list, "java/util/List", "size", "()I", &[])?
                .i()?;
        Ok((list, size))
    }

    pub fn get_entities_in_aabb(
        &self,
        ctx: &mut JvmContext<'local>,
        min_x: f64,
        min_y: f64,
        min_z: f64,
        max_x: f64,
        max_y: f64,
        max_z: f64,
    ) -> Result<Vec<JObject<'local>>, FabricError> {
        let (list, size) =
            self.query_entities_in_aabb_list(ctx, (min_x, min_y, min_z), (max_x, max_y, max_z))?;
        static GET_MID: OnceLock<CachedMethodId> = OnceLock::new();
        let mut out = Vec::with_capacity(size.max(0) as usize);
        for i in 0..size {
            let elem = call_method_cached(
                &GET_MID,
                &mut ctx.env,
                &list,
                "java/util/List",
                "get",
                "(I)Ljava/lang/Object;",
                &[JValue::Int(i)],
            )?
            .l()?;
            out.push(elem);
        }
        Ok(out)
    }

    /// Iterate entities intersecting `[min, max]` inside a bounded per-element JNI local frame.
    pub fn visit_entities_in_aabb<F>(
        &self,
        ctx: &mut JvmContext<'local>,
        min: (f64, f64, f64),
        max: (f64, f64, f64),
        mut visitor: F,
    ) -> Result<(), FabricError>
    where
        F: FnMut(&mut JvmContext<'_>, &Entity<'_>) -> Result<(), FabricError>,
    {
        let (list, size) = self.query_entities_in_aabb_list(ctx, min, max)?;
        static GET_MID: OnceLock<CachedMethodId> = OnceLock::new();
        for i in 0..size {
            ctx.with_local_frame(16, |fc| {
                let list_ref = fc.borrow_raw_obj(&list);
                let elem = call_method_cached(
                    &GET_MID,
                    &mut fc.env,
                    &list_ref,
                    "java/util/List",
                    "get",
                    "(I)Ljava/lang/Object;",
                    &[JValue::Int(i)],
                )?
                .l()?;
                let entity = Entity(elem);
                visitor(fc, &entity)
            })?;
        }
        Ok(())
    }

    pub fn is_item_entity(
        &self,
        ctx: &mut JvmContext<'local>,
        entity: &JObject<'local>,
    ) -> Result<bool, FabricError> {
        let cls = ctx.find_class("net/minecraft/world/entity/item/ItemEntity")?;
        Ok(ctx.env.is_instance_of(entity, cls)?)
    }

    /// Spawns a client/shared particle in the level (`Level.addParticle`).
    pub fn add_particle(
        &self,
        ctx: &mut JvmContext<'local>,
        particle: &SimpleParticleType<'local>,
        pos: (f64, f64, f64),
        vel: (f64, f64, f64),
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/Level",
            "addParticle",
            "(Lnet/minecraft/core/particles/ParticleOptions;DDDDDD)V",
            &[
                JValue::Object(&particle.0),
                JValue::Double(pos.0),
                JValue::Double(pos.1),
                JValue::Double(pos.2),
                JValue::Double(vel.0),
                JValue::Double(vel.1),
                JValue::Double(vel.2),
            ],
        )?;
        Ok(())
    }
}

impl<'local> AsRef<JObject<'local>> for Level<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Level<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/level/Level";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.minecraft.server.level.ServerLevel`.
#[repr(transparent)]
#[derive(Debug)]
pub struct ServerLevel<'local>(pub(crate) JObject<'local>);

impl<'local> ServerLevel<'local> {
    pub fn as_level(&self) -> Level<'local> {
        Level(unsafe { JObject::from_raw(self.0.as_raw()) })
    }

    /// Borrow this `ServerLevel` as a `Level` without transferring JNI ownership.
    pub fn borrow_level(&self) -> crate::runtime::Borrowed<'_, 'local, Level<'local>> {
        crate::runtime::Borrowed::new(&self.0)
    }

    pub fn get_block_state(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
    ) -> Result<BlockState<'local>, FabricError> {
        self.borrow_level().get_block_state(ctx, pos)
    }

    pub fn set_block(
        &self,
        ctx: &mut JvmContext<'local>,
        pos: &BlockPos<'local>,
        state: &BlockState<'local>,
        flags: i32,
    ) -> Result<bool, FabricError> {
        self.borrow_level().set_block(ctx, pos, state, flags)
    }

    pub fn send_item_particles(
        &self,
        ctx: &mut JvmContext<'local>,
        item: &Item<'local>,
        x: f64,
        y: f64,
        z: f64,
        count: i32,
        dx: f64,
        dy: f64,
        dz: f64,
        speed: f64,
    ) -> Result<(), FabricError> {
        let pt_cls = ctx.find_class("net/minecraft/core/particles/ParticleTypes")?;
        let item_pt = ctx
            .env
            .get_static_field(
                &pt_cls,
                "ITEM",
                "Lnet/minecraft/core/particles/ParticleType;",
            )?
            .l()?;
        static IPO_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let opt = new_object_cached(
            &IPO_CTOR,
            &mut ctx.env,
            "net/minecraft/core/particles/ItemParticleOption",
            "(Lnet/minecraft/core/particles/ParticleType;Lnet/minecraft/world/item/Item;)V",
            &[JValue::Object(&item_pt), JValue::Object(item.as_jobject())],
        )?;
        static SEND_P: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SEND_P,
            &mut ctx.env,
            &self.0,
            "net/minecraft/server/level/ServerLevel",
            "sendParticles",
            "(Lnet/minecraft/core/particles/ParticleOptions;DDDIDDDD)I",
            &[
                JValue::Object(&opt),
                JValue::Double(x),
                JValue::Double(y),
                JValue::Double(z),
                JValue::Int(count),
                JValue::Double(dx),
                JValue::Double(dy),
                JValue::Double(dz),
                JValue::Double(speed),
            ],
        )?;
        Ok(())
    }

    pub fn send_simple_particles(
        &self,
        ctx: &mut JvmContext<'local>,
        particle_field: &str,
        x: f64,
        y: f64,
        z: f64,
        count: i32,
        dx: f64,
        dy: f64,
        dz: f64,
        speed: f64,
    ) -> Result<(), FabricError> {
        let pt_cls = ctx.find_class("net/minecraft/core/particles/ParticleTypes")?;
        let ptype = ctx
            .env
            .get_static_field(
                &pt_cls,
                particle_field,
                "Lnet/minecraft/core/particles/SimpleParticleType;",
            )?
            .l()?;
        static SEND_P: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SEND_P,
            &mut ctx.env,
            &self.0,
            "net/minecraft/server/level/ServerLevel",
            "sendParticles",
            "(Lnet/minecraft/core/particles/ParticleOptions;DDDIDDDD)I",
            &[
                JValue::Object(&ptype),
                JValue::Double(x),
                JValue::Double(y),
                JValue::Double(z),
                JValue::Int(count),
                JValue::Double(dx),
                JValue::Double(dy),
                JValue::Double(dz),
                JValue::Double(speed),
            ],
        )?;
        Ok(())
    }

    /// Broadcasts `SimpleParticleType` particles from the server to nearby players (`ServerLevel.sendParticles`).
    pub fn send_particles(
        &self,
        ctx: &mut JvmContext<'local>,
        particle: &SimpleParticleType<'local>,
        pos: (f64, f64, f64),
        count: i32,
        delta: (f64, f64, f64),
        speed: f64,
    ) -> Result<i32, FabricError> {
        static SEND_P: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &SEND_P,
            &mut ctx.env,
            &self.0,
            "net/minecraft/server/level/ServerLevel",
            "sendParticles",
            "(Lnet/minecraft/core/particles/ParticleOptions;DDDIDDDD)I",
            &[
                JValue::Object(&particle.0),
                JValue::Double(pos.0),
                JValue::Double(pos.1),
                JValue::Double(pos.2),
                JValue::Int(count),
                JValue::Double(delta.0),
                JValue::Double(delta.1),
                JValue::Double(delta.2),
                JValue::Double(speed),
            ],
        )?
        .i()?)
    }
}

/// Wrapper for `net.minecraft.core.particles.SimpleParticleType` (implements `ParticleOptions`).
#[repr(transparent)]
#[derive(Debug)]
pub struct SimpleParticleType<'local>(pub JObject<'local>);

impl<'local> AsRef<JObject<'local>> for SimpleParticleType<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for SimpleParticleType<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/core/particles/SimpleParticleType";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Standard vanilla `net.minecraft.core.particles.ParticleTypes` lookups.
pub struct ParticleTypes;

impl ParticleTypes {
    pub fn by_field<'local>(
        ctx: &mut JvmContext<'local>,
        field_name: &str,
    ) -> Result<SimpleParticleType<'local>, FabricError> {
        let cls_name = "net/minecraft/core/particles/ParticleTypes";
        let desc = "Lnet/minecraft/core/particles/SimpleParticleType;";
        let cls = ctx.find_class(cls_name)?;
        let mf = crate::mappings::remap_field(&mut ctx.env, cls_name, field_name, desc);
        let md = crate::mappings::remap_descriptor(&mut ctx.env, desc);
        Ok(SimpleParticleType(
            ctx.env.get_static_field(cls, &*mf, &md)?.l()?,
        ))
    }

    pub fn flame<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<SimpleParticleType<'local>, FabricError> {
        Self::by_field(ctx, "FLAME")
    }

    pub fn smoke<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<SimpleParticleType<'local>, FabricError> {
        Self::by_field(ctx, "SMOKE")
    }

    pub fn heart<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<SimpleParticleType<'local>, FabricError> {
        Self::by_field(ctx, "HEART")
    }

    pub fn crit<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<SimpleParticleType<'local>, FabricError> {
        Self::by_field(ctx, "CRIT")
    }

    pub fn happy_villager<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<SimpleParticleType<'local>, FabricError> {
        Self::by_field(ctx, "HAPPY_VILLAGER")
    }

    pub fn note<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<SimpleParticleType<'local>, FabricError> {
        Self::by_field(ctx, "NOTE")
    }

    pub fn portal<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<SimpleParticleType<'local>, FabricError> {
        Self::by_field(ctx, "PORTAL")
    }

    pub fn cloud<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<SimpleParticleType<'local>, FabricError> {
        Self::by_field(ctx, "CLOUD")
    }

    pub fn soul_fire_flame<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<SimpleParticleType<'local>, FabricError> {
        Self::by_field(ctx, "SOUL_FIRE_FLAME")
    }
}

impl<'local> AsRef<JObject<'local>> for ServerLevel<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for ServerLevel<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/server/level/ServerLevel";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.minecraft.world.item.context.BlockPlaceContext`.
#[repr(transparent)]
#[derive(Debug)]
pub struct BlockPlaceContext<'local>(pub JObject<'local>);

impl<'local> BlockPlaceContext<'local> {
    pub fn get_level(&self, ctx: &mut JvmContext<'local>) -> Result<Level<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/UseOnContext",
            "getLevel",
            "()Lnet/minecraft/world/level/Level;",
            &[],
        )?
        .l()?;
        Ok(Level::from_jobject(obj))
    }

    pub fn get_clicked_pos(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<BlockPos<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/BlockPlaceContext",
            "getClickedPos",
            "()Lnet/minecraft/core/BlockPos;",
            &[],
        )?
        .l()?;
        Ok(BlockPos::from_jobject(obj))
    }

    pub fn get_clicked_face(&self, ctx: &mut JvmContext<'local>) -> Result<Direction, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/UseOnContext",
            "getClickedFace",
            "()Lnet/minecraft/core/Direction;",
            &[],
        )?
        .l()?;
        Direction::from_java(ctx, &obj)
    }

    pub fn get_nearest_looking_direction(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<Direction, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/BlockPlaceContext",
            "getNearestLookingDirection",
            "()Lnet/minecraft/core/Direction;",
            &[],
        )?
        .l()?;
        Direction::from_java(ctx, &obj)
    }

    pub fn get_horizontal_direction(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<Direction, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/UseOnContext",
            "getHorizontalDirection",
            "()Lnet/minecraft/core/Direction;",
            &[],
        )?
        .l()?;
        Direction::from_java(ctx, &obj)
    }

    pub fn get_nearest_looking_directions(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<Vec<Direction>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let arr_obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/BlockPlaceContext",
            "getNearestLookingDirections",
            "()[Lnet/minecraft/core/Direction;",
            &[],
        )?
        .l()?;
        let arr: jni::objects::JObjectArray = arr_obj.into();
        let len = ctx.env.get_array_length(&arr)?;
        let mut out = Vec::with_capacity(len as usize);
        for i in 0..len {
            let elem = ctx.env.get_object_array_element(&arr, i)?;
            let dir = Direction::from_java(ctx, &elem);
            let _ = ctx.env.delete_local_ref(elem);
            out.push(dir?);
        }
        Ok(out)
    }

    pub fn get_player(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<Option<crate::api::entity::Player<'local>>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/UseOnContext",
            "getPlayer",
            "()Lnet/minecraft/world/entity/player/Player;",
            &[],
        )?
        .l()?;
        if obj.is_null() {
            Ok(None)
        } else {
            Ok(Some(crate::api::entity::Player::from_jobject(obj)))
        }
    }

    pub fn is_player_shift_down(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        if let Some(p) = self.get_player(ctx)? {
            p.is_shift_key_down(ctx)
        } else {
            Ok(false)
        }
    }

    pub fn replacing_water(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        let level = self.get_level(ctx)?;
        let pos = self.get_clicked_pos(ctx)?;
        let fs = level.get_fluid_state(ctx, &pos)?;
        fs.is_still_water(ctx)
    }
}

/// Wrapper for `net.minecraft.world.phys.shapes.VoxelShape`.
#[repr(transparent)]
#[derive(Debug)]
pub struct VoxelShape<'local>(JObject<'local>);

impl<'local> VoxelShape<'local> {
    pub fn into_jobject(self) -> JObject<'local> {
        self.0
    }

    pub fn box_shape(
        ctx: &mut JvmContext<'local>,
        x1: f64,
        y1: f64,
        z1: f64,
        x2: f64,
        y2: f64,
        z2: f64,
    ) -> Result<Self, FabricError> {
        static BOX_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let val = call_static_method_cached(
            &BOX_ID,
            &mut ctx.env,
            "net/minecraft/world/level/block/Block",
            "box",
            "(DDDDDD)Lnet/minecraft/world/phys/shapes/VoxelShape;",
            &[
                JValue::Double(x1),
                JValue::Double(y1),
                JValue::Double(z1),
                JValue::Double(x2),
                JValue::Double(y2),
                JValue::Double(z2),
            ],
        )?;
        Ok(Self(val.l()?))
    }

    pub fn or(
        ctx: &mut JvmContext<'local>,
        a: &VoxelShape<'local>,
        b: &VoxelShape<'local>,
    ) -> Result<Self, FabricError> {
        static OR_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let val = call_static_method_cached(
            &OR_ID,
            &mut ctx.env,
            "net/minecraft/world/phys/shapes/Shapes",
            "or",
            "(Lnet/minecraft/world/phys/shapes/VoxelShape;Lnet/minecraft/world/phys/shapes/VoxelShape;)Lnet/minecraft/world/phys/shapes/VoxelShape;",
            &[JValue::Object(&a.0), JValue::Object(&b.0)],
        )?;
        Ok(Self(val.l()?))
    }

    pub fn or_boxes(
        ctx: &mut JvmContext<'local>,
        boxes: &[(f64, f64, f64, f64, f64, f64)],
    ) -> Result<Self, FabricError> {
        let mut iter = boxes.iter();
        let Some(&(x1, y1, z1, x2, y2, z2)) = iter.next() else {
            return Self::box_shape(ctx, 0.0, 0.0, 0.0, 16.0, 16.0, 16.0);
        };
        let mut acc = Self::box_shape(ctx, x1, y1, z1, x2, y2, z2)?;
        for &(bx1, by1, bz1, bx2, by2, bz2) in iter {
            let next_acc = Self(ctx.with_local_frame_returning_obj(8, |fc| {
                let acc_b = fc.borrow_outer::<VoxelShape>(&acc.0);
                let next = VoxelShape::box_shape(fc, bx1, by1, bz1, bx2, by2, bz2)?;
                let merged = VoxelShape::or(fc, &acc_b, &next)?;
                Ok(merged.into_jobject())
            })?);
            let _ = ctx.env.delete_local_ref(acc.0);
            acc = next_acc;
        }
        Ok(acc)
    }

    pub fn block_shape(ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        Self::box_shape(ctx, 0.0, 0.0, 0.0, 16.0, 16.0, 16.0)
    }
}

impl<'local> AsRef<JObject<'local>> for VoxelShape<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for VoxelShape<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/phys/shapes/VoxelShape";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.minecraft.world.phys.BlockHitResult`.
#[repr(transparent)]
#[derive(Debug)]
pub struct BlockHitResult<'local>(pub JObject<'local>);

impl<'local> BlockHitResult<'local> {
    pub fn get_direction(&self, ctx: &mut JvmContext<'local>) -> Result<Direction, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/phys/BlockHitResult",
            "getDirection",
            "()Lnet/minecraft/core/Direction;",
            &[],
        )?
        .l()?;
        Direction::from_java(ctx, &obj)
    }

    pub fn get_block_pos(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<BlockPos<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/phys/BlockHitResult",
            "getBlockPos",
            "()Lnet/minecraft/core/BlockPos;",
            &[],
        )?
        .l()?;
        Ok(BlockPos::from_jobject(obj))
    }

    pub fn get_location(&self, ctx: &mut JvmContext<'local>) -> Result<(f64, f64, f64), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let vec = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/phys/HitResult",
            "getLocation",
            "()Lnet/minecraft/world/phys/Vec3;",
            &[],
        )?
        .l()?;
        read_vec3(ctx, &vec)
    }
}

/// Wrapper for `net.minecraft.world.item.context.UseOnContext`.
#[repr(transparent)]
#[derive(Debug)]
pub struct UseOnContext<'local>(pub JObject<'local>);

impl<'local> UseOnContext<'local> {
    pub fn as_jobject(&self) -> &JObject<'local> {
        &self.0
    }

    pub fn get_level(&self, ctx: &mut JvmContext<'local>) -> Result<Level<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/UseOnContext",
            "getLevel",
            "()Lnet/minecraft/world/level/Level;",
            &[],
        )?
        .l()?;
        Ok(Level::from_jobject(obj))
    }

    pub fn get_clicked_pos(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<BlockPos<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/UseOnContext",
            "getClickedPos",
            "()Lnet/minecraft/core/BlockPos;",
            &[],
        )?
        .l()?;
        Ok(BlockPos::from_jobject(obj))
    }

    pub fn get_clicked_face(&self, ctx: &mut JvmContext<'local>) -> Result<Direction, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/UseOnContext",
            "getClickedFace",
            "()Lnet/minecraft/core/Direction;",
            &[],
        )?
        .l()?;
        Direction::from_java(ctx, &obj)
    }

    pub fn get_click_location(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<(f64, f64, f64), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let vec = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/UseOnContext",
            "getClickLocation",
            "()Lnet/minecraft/world/phys/Vec3;",
            &[],
        )?
        .l()?;
        read_vec3(ctx, &vec)
    }

    pub fn get_player(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<Option<crate::api::Player<'local>>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/UseOnContext",
            "getPlayer",
            "()Lnet/minecraft/world/entity/player/Player;",
            &[],
        )?
        .l()?;
        if obj.is_null() {
            Ok(None)
        } else {
            Ok(Some(crate::api::Player::from_jobject(obj)))
        }
    }

    pub fn get_item_in_hand(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<ItemStack<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/context/UseOnContext",
            "getItemInHand",
            "()Lnet/minecraft/world/item/ItemStack;",
            &[],
        )?
        .l()?;
        Ok(ItemStack::from_jobject(obj))
    }
}

macro_rules! mc_world_obj {
    ($name:ident, $java_cls:expr) => {
        impl<'local> AsRef<JObject<'local>> for $name<'local> {
            fn as_ref(&self) -> &JObject<'local> {
                &self.0
            }
        }

        impl<'local> McObject<'local> for $name<'local> {
            const JAVA_CLASS: &'static str = $java_cls;
            fn from_jobject(obj: JObject<'local>) -> Self {
                Self(obj)
            }
        }
    };
}

mc_world_obj!(FluidState, "net/minecraft/world/level/material/FluidState");
mc_world_obj!(ItemEntity, "net/minecraft/world/entity/item/ItemEntity");
mc_world_obj!(BlockPlaceContext, "net/minecraft/world/item/context/BlockPlaceContext");
mc_world_obj!(BlockHitResult, "net/minecraft/world/phys/BlockHitResult");
mc_world_obj!(UseOnContext, "net/minecraft/world/item/context/UseOnContext");

pub fn unused_ident_class_anchor(ctx: &mut JvmContext<'_>) -> &'static str {
    identifier_java_class(ctx)
}
