//! LLVM code for automatic heap boxing: recursive types (`Tree?` as a nullable
//! refcounted heap pointer) and dynamic interface values (`{ data, vtable }`).

use inkwell::AddressSpace;
use inkwell::module::Linkage;
use inkwell::types::{BasicMetadataTypeEnum, BasicType, StructType};
use inkwell::values::{BasicValueEnum, PointerValue};

use jolt_sema::types::{Object, Type};
use jolt_syntax::syntax::{Argument, ExprId, Name};

use super::generator::{Built, Generator};

const CLONE_SLOT: u64 = 0;
const SHOW_SLOT: u64 = 1;
const METHOD_BASE: u64 = 2;

impl<'ctx> Generator<'ctx, '_> {
    pub(super) fn interface_fat_type(&self) -> StructType<'ctx> {
        let ptr = self.context.ptr_type(AddressSpace::default());
        self.context.struct_type(&[ptr.into(), ptr.into()], false)
    }

    pub(super) fn is_boxed_optional(&self, ty: Type) -> bool {
        matches!(
            ty,
            Type::Optional(optional)
                if matches!(
                    self.types.inner(optional),
                    Type::Object(object) if self.types.is_recursive(object)
                )
        )
    }

    /// Declares and defines all heap-box drop/clone/eq/show helpers for recursive
    /// objects and vtables for every `(class, interface)` pair that is boxed.
    pub(super) fn define_boxed_helpers(&mut self) -> Built<()> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let void = self.context.void_type();
        let bool_ty = self.context.bool_type();

        let recursive = self.types.recursive_objects();
        let mut boxed_pairs: Vec<(Object, Object)> =
            self.types.boxed_interfaces().iter().copied().collect();
        boxed_pairs.sort_by_key(|&(c, i)| (c.index_raw(), i.index_raw()));

        let mut all_boxed_objects: Vec<Object> = recursive.clone();
        for &(class, _) in &boxed_pairs {
            if !all_boxed_objects.contains(&class) {
                all_boxed_objects.push(class);
            }
        }

        // Phase 1: declare all helper functions so recursive bodies can call each other.
        for &obj in &all_boxed_objects {
            let id = obj.index_raw();
            let drop_ty = void.fn_type(&[pointer.into()], false);
            let drop_fn = self.module.add_function(
                &format!("jolt.box.drop.{id}"),
                drop_ty,
                Some(Linkage::Private),
            );
            self.box_drops.insert(obj, drop_fn);

            let clone_ty = pointer.fn_type(&[pointer.into()], false);
            let clone_fn = self.module.add_function(
                &format!("jolt.box.clone.{id}"),
                clone_ty,
                Some(Linkage::Private),
            );
            self.box_clones.insert(obj, clone_fn);
        }

        for &obj in &recursive {
            let id = obj.index_raw();
            let obj_ty = self.object_type(obj);
            let obj_clone_ty = obj_ty.fn_type(&[pointer.into()], false);
            let obj_clone_fn = self.module.add_function(
                &format!("jolt.obj.clone.{id}"),
                obj_clone_ty,
                Some(Linkage::Private),
            );
            self.recursive_clones.insert(obj, obj_clone_fn);

            let eq_ty = bool_ty.fn_type(&[pointer.into(), pointer.into()], false);
            let eq_fn = self.module.add_function(
                &format!("jolt.obj.eq.{id}"),
                eq_ty,
                Some(Linkage::Private),
            );
            self.recursive_eqs.insert(obj, eq_fn);

            let show_ty = void.fn_type(&[pointer.into(), pointer.into()], false);
            let show_fn = self.module.add_function(
                &format!("jolt.obj.show.{id}"),
                show_ty,
                Some(Linkage::Private),
            );
            self.recursive_shows.insert(obj, show_fn);
        }

        // Phase 2: define bodies of drop, clone, recursive clone/eq/show.
        for &obj in &all_boxed_objects {
            self.define_box_drop(obj)?;
            self.define_box_clone(obj)?;
        }

        for &obj in &recursive {
            self.define_recursive_clone(obj)?;
            self.define_recursive_eq(obj)?;
            self.define_recursive_show(obj)?;
        }

        // Phase 3: define vtables for every `(class, interface)` pair.
        for &(class, interface) in &boxed_pairs {
            self.define_vtable(class, interface)?;
        }

        Ok(())
    }

    fn define_box_drop(&mut self, obj: Object) -> Built<()> {
        let func = self.box_drops[&obj];
        let entry = self.context.append_basic_block(func, "entry");
        self.builder.position_at_end(entry);
        let payload = func
            .get_nth_param(0)
            .expect("drop takes payload")
            .into_pointer_value();
        let val = self
            .builder
            .build_load(self.object_type(obj), payload, "val")?;
        self.end(val, Type::Object(obj))?;
        self.builder.build_return(None)?;
        Ok(())
    }

    fn define_box_clone(&mut self, obj: Object) -> Built<()> {
        let func = self.box_clones[&obj];
        let pointer = self.context.ptr_type(AddressSpace::default());
        let entry = self.context.append_basic_block(func, "entry");
        let is_null_bb = self.context.append_basic_block(func, "null");
        let copy_bb = self.context.append_basic_block(func, "copy");
        self.builder.position_at_end(entry);
        let payload = func
            .get_nth_param(0)
            .expect("clone takes payload")
            .into_pointer_value();
        let null = self.builder.build_is_null(payload, "is_null")?;
        self.builder
            .build_conditional_branch(null, is_null_bb, copy_bb)?;

        self.builder.position_at_end(is_null_bb);
        self.builder.build_return(Some(&pointer.const_null()))?;

        self.builder.position_at_end(copy_bb);
        let val = self
            .builder
            .build_load(self.object_type(obj), payload, "val")?;
        self.retain(val, Type::Object(obj))?;
        let own = self.copied(val, Type::Object(obj))?;
        let boxed = self.box_value(own, obj)?;
        self.builder.build_return(Some(&boxed))?;
        Ok(())
    }

    fn define_recursive_clone(&mut self, obj: Object) -> Built<()> {
        let func = self.recursive_clones[&obj];
        let entry = self.context.append_basic_block(func, "entry");
        self.builder.position_at_end(entry);
        let src_ptr = func
            .get_nth_param(0)
            .expect("clone takes src")
            .into_pointer_value();
        let val = self
            .builder
            .build_load(self.object_type(obj), src_ptr, "val")?;
        let own = self.copied_object_fields(obj, val)?;
        self.builder.build_return(Some(&own))?;
        Ok(())
    }

    fn define_recursive_eq(&mut self, obj: Object) -> Built<()> {
        let func = self.recursive_eqs[&obj];
        let entry = self.context.append_basic_block(func, "entry");
        self.builder.position_at_end(entry);
        let left_ptr = func
            .get_nth_param(0)
            .expect("eq takes left")
            .into_pointer_value();
        let right_ptr = func
            .get_nth_param(1)
            .expect("eq takes right")
            .into_pointer_value();
        let struct_ty = self.object_type(obj);
        let left = self.builder.build_load(struct_ty, left_ptr, "left")?;
        let right = self.builder.build_load(struct_ty, right_ptr, "right")?;
        let same = self.objects_equal_fields(obj, left, right)?;
        self.builder.build_return(Some(&same))?;
        Ok(())
    }

    fn define_recursive_show(&mut self, obj: Object) -> Built<()> {
        let func = self.recursive_shows[&obj];
        let entry = self.context.append_basic_block(func, "entry");
        self.builder.position_at_end(entry);
        let shown = func
            .get_nth_param(0)
            .expect("show takes shown")
            .into_pointer_value();
        let val_ptr = func
            .get_nth_param(1)
            .expect("show takes val")
            .into_pointer_value();
        let val = self
            .builder
            .build_load(self.object_type(obj), val_ptr, "val")?;
        self.show_object_fields(shown, val, obj)?;
        self.builder.build_return(None)?;
        Ok(())
    }

    fn define_vtable(&mut self, class: Object, interface: Object) -> Built<()> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let void = self.context.void_type();
        let c_id = class.index_raw();
        let i_id = interface.index_raw();

        // Slot 0: clone thunk `(ptr) -> ptr`.
        let clone_ptr = self.box_clones[&class].as_global_value().as_pointer_value();

        // Slot 1: show thunk `(shown: ptr, data: ptr) -> void`.
        let show_fn = self.module.add_function(
            &format!("jolt.vtable.show.{c_id}.{i_id}"),
            void.fn_type(&[pointer.into(), pointer.into()], false),
            Some(Linkage::Private),
        );
        let entry = self.context.append_basic_block(show_fn, "entry");
        self.builder.position_at_end(entry);
        let shown = show_fn
            .get_nth_param(0)
            .expect("show thunk takes shown")
            .into_pointer_value();
        let data = show_fn
            .get_nth_param(1)
            .expect("show thunk takes data")
            .into_pointer_value();
        let val = self
            .builder
            .build_load(self.object_type(class), data, "val")?;
        self.show(shown, val, Type::Object(class))?;
        self.builder.build_return(None)?;

        let mut slots: Vec<PointerValue<'ctx>> =
            vec![clone_ptr, show_fn.as_global_value().as_pointer_value()];

        // Slots 2..: concrete class methods in interface method order.
        let methods = self.types.interface_methods(interface).to_vec();
        for (name, _) in &methods {
            let class_method = self
                .types
                .class_method(class, name.symbol)
                .expect("the checker ensures the class implements every interface method");
            let fn_val = self.functions[&class_method];
            slots.push(fn_val.as_global_value().as_pointer_value());
        }

        // Remaining slots: field-pointer thunks `(data: ptr) -> ptr` in interface field order.
        let iface_fields = self.types.fields(interface).to_vec();
        let class_fields = self.types.fields(class).to_vec();
        let class_struct = self.object_type(class);
        for (f_idx, iface_field) in iface_fields.iter().enumerate() {
            let class_idx = class_fields
                .iter()
                .position(|f| f.name == iface_field.name)
                .expect("the checker ensures the class has every interface field")
                as u32;
            let field_fn = self.module.add_function(
                &format!("jolt.vtable.field.{c_id}.{i_id}.{f_idx}"),
                pointer.fn_type(&[pointer.into()], false),
                Some(Linkage::Private),
            );
            let bb = self.context.append_basic_block(field_fn, "entry");
            self.builder.position_at_end(bb);
            let data = field_fn
                .get_nth_param(0)
                .expect("field thunk takes data")
                .into_pointer_value();
            let gep = self
                .builder
                .build_struct_gep(class_struct, data, class_idx, "field")?;
            self.builder.build_return(Some(&gep))?;
            slots.push(field_fn.as_global_value().as_pointer_value());
        }

        let vtable_arr = pointer.const_array(&slots);
        let global = self.module.add_global(
            pointer.array_type(slots.len() as u32),
            None,
            &format!("jolt.vtable.{c_id}.{i_id}"),
        );
        global.set_initializer(&vtable_arr);
        global.set_constant(true);
        global.set_linkage(Linkage::Private);
        self.vtables
            .insert((class, interface), global.as_pointer_value());
        Ok(())
    }

    pub(super) fn box_value(
        &self,
        value: BasicValueEnum<'ctx>,
        object: Object,
    ) -> Built<PointerValue<'ctx>> {
        let size = self.target.get_abi_size(&self.object_type(object));
        let size_val = self.size_type.const_int(size, false);
        let drop_ptr = self.box_drops[&object].as_global_value().as_pointer_value();
        let call = self.builder.build_call(
            self.runtime.box_new,
            &[size_val.into(), drop_ptr.into()],
            "box",
        )?;
        let payload = call
            .try_as_basic_value()
            .expect_basic("`jolt_box_new` returns a pointer")
            .into_pointer_value();
        self.builder.build_store(payload, value)?;
        Ok(payload)
    }

    pub(super) fn box_for_interface(
        &self,
        value: BasicValueEnum<'ctx>,
        class: Object,
        interface: Object,
    ) -> Built<BasicValueEnum<'ctx>> {
        let data = self.box_value(value, class)?;
        let vtable = self.vtables[&(class, interface)];
        let fat = self.interface_fat_type().get_undef();
        let fat = self.builder.build_insert_value(fat, data, 0, "data")?;
        let fat = self.builder.build_insert_value(fat, vtable, 1, "iface")?;
        Ok(fat.into_struct_value().into())
    }

    pub(super) fn clone_boxed_optional(
        &mut self,
        value: BasicValueEnum<'ctx>,
        object: Object,
    ) -> Built<BasicValueEnum<'ctx>> {
        let ptr = value.into_pointer_value();
        let call = self
            .builder
            .build_call(self.box_clones[&object], &[ptr.into()], "cloned")?;
        let cloned = call
            .try_as_basic_value()
            .expect_basic("`box_clone` returns a pointer");
        self.builder
            .build_call(self.runtime.box_release, &[ptr.into()], "")?;
        Ok(cloned)
    }

    pub(super) fn clone_interface_value(
        &self,
        value: BasicValueEnum<'ctx>,
    ) -> Built<BasicValueEnum<'ctx>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let fat = value.into_struct_value();
        let data = self
            .builder
            .build_extract_value(fat, 0, "data")?
            .into_pointer_value();
        let vtable = self
            .builder
            .build_extract_value(fat, 1, "vtable")?
            .into_pointer_value();
        let slot_idx = self.size_type.const_int(CLONE_SLOT, false);
        // SAFETY: slot 0 of every interface vtable is `clone_fn`.
        let fn_slot = unsafe {
            self.builder
                .build_gep(pointer, vtable, &[slot_idx], "clone_slot")?
        };
        let fn_ptr = self
            .builder
            .build_load(pointer, fn_slot, "clone_fn")?
            .into_pointer_value();
        let fn_ty = pointer.fn_type(&[pointer.into()], false);
        let call = self
            .builder
            .build_indirect_call(fn_ty, fn_ptr, &[data.into()], "cloned")?;
        let new_data = call
            .try_as_basic_value()
            .expect_basic("vtable clone returns a pointer");
        self.builder
            .build_call(self.runtime.box_release, &[data.into()], "")?;
        let out = self.interface_fat_type().get_undef();
        let out = self.builder.build_insert_value(out, new_data, 0, "data")?;
        let out = self.builder.build_insert_value(out, vtable, 1, "iface")?;
        Ok(out.into_struct_value().into())
    }

    pub(super) fn show_interface_value(
        &self,
        shown: PointerValue<'ctx>,
        value: BasicValueEnum<'ctx>,
    ) -> Built<()> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let fat = value.into_struct_value();
        let data = self
            .builder
            .build_extract_value(fat, 0, "data")?
            .into_pointer_value();
        let vtable = self
            .builder
            .build_extract_value(fat, 1, "vtable")?
            .into_pointer_value();
        let slot_idx = self.size_type.const_int(SHOW_SLOT, false);
        // SAFETY: slot 1 of every interface vtable is `show_fn`.
        let fn_slot = unsafe {
            self.builder
                .build_gep(pointer, vtable, &[slot_idx], "show_slot")?
        };
        let fn_ptr = self
            .builder
            .build_load(pointer, fn_slot, "show_fn")?
            .into_pointer_value();
        let fn_ty = self
            .context
            .void_type()
            .fn_type(&[pointer.into(), pointer.into()], false);
        self.builder
            .build_indirect_call(fn_ty, fn_ptr, &[shown.into(), data.into()], "")?;
        Ok(())
    }

    pub(super) fn interface_field_place(
        &self,
        place: PointerValue<'ctx>,
        interface: Object,
        name: Name,
    ) -> Built<(PointerValue<'ctx>, Type)> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let fields = self.types.fields(interface);
        let field_idx = fields
            .iter()
            .position(|f| f.name == name.symbol)
            .expect("the checker accepts only a field the interface declares");
        let field_ty = fields[field_idx].ty;
        let fat = self
            .builder
            .build_load(self.interface_fat_type(), place, "iface")?
            .into_struct_value();
        let data = self
            .builder
            .build_extract_value(fat, 0, "data")?
            .into_pointer_value();
        let vtable = self
            .builder
            .build_extract_value(fat, 1, "vtable")?
            .into_pointer_value();
        let slot =
            METHOD_BASE + self.types.interface_methods(interface).len() as u64 + field_idx as u64;
        let slot_idx = self.size_type.const_int(slot, false);
        // SAFETY: `slot` is the vtable field-getter entry for `field_idx`.
        let fn_slot = unsafe {
            self.builder
                .build_gep(pointer, vtable, &[slot_idx], "field_slot")?
        };
        let fn_ptr = self
            .builder
            .build_load(pointer, fn_slot, "field_fn")?
            .into_pointer_value();
        let fn_ty = pointer.fn_type(&[pointer.into()], false);
        let call = self
            .builder
            .build_indirect_call(fn_ty, fn_ptr, &[data.into()], "field")?;
        let field_ptr = call
            .try_as_basic_value()
            .expect_basic("field thunk returns a pointer")
            .into_pointer_value();
        Ok((field_ptr, field_ty))
    }

    pub(super) fn interface_method_call(
        &mut self,
        object: ExprId,
        interface: Object,
        name: Name,
        args: &[Argument],
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let so_far = self.held_so_far();
        let (place, lent) = self.lend(object)?;
        self.hold_lent(&lent);
        let result = self.interface_method_call_on_place(interface, name, args, place, so_far)?;
        self.take_back(lent)?;
        Ok(result)
    }

    pub(super) fn interface_method_call_on_place(
        &mut self,
        interface: Object,
        name: Name,
        args: &[Argument],
        place: PointerValue<'ctx>,
        so_far: usize,
    ) -> Built<Option<BasicValueEnum<'ctx>>> {
        let pointer = self.context.ptr_type(AddressSpace::default());
        let methods = self.types.interface_methods(interface);
        let (method_idx, &(_, asked_fn)) = methods
            .iter()
            .enumerate()
            .find(|(_, (m, _))| m.symbol == name.symbol)
            .expect("the checker accepts only a method the interface declares");
        let (params, result_ty) = match self
            .types
            .interface_method_signature(interface, name.symbol)
        {
            Some((params, result)) => (params.clone(), *result),
            None => (
                self.types.params(asked_fn).to_vec(),
                self.types.result(asked_fn),
            ),
        };
        let has_rest = self
            .tree
            .function(asked_fn)
            .params
            .last()
            .is_some_and(|p| p.rest);
        let (mut values, lent) = self.arguments_for(None, &params, args, has_rest, false)?;

        let fat = self
            .builder
            .build_load(self.interface_fat_type(), place, "iface")?
            .into_struct_value();
        let data = self
            .builder
            .build_extract_value(fat, 0, "data")?
            .into_pointer_value();
        let vtable = self
            .builder
            .build_extract_value(fat, 1, "vtable")?
            .into_pointer_value();
        values.push(data.into());

        let slot = METHOD_BASE + method_idx as u64;
        let slot_idx = self.size_type.const_int(slot, false);
        // SAFETY: `slot` is the vtable method entry for `method_idx`.
        let fn_slot = unsafe {
            self.builder
                .build_gep(pointer, vtable, &[slot_idx], "method_slot")?
        };
        let fn_ptr = self
            .builder
            .build_load(pointer, fn_slot, "method_fn")?
            .into_pointer_value();

        let mut llvm_params: Vec<BasicMetadataTypeEnum<'ctx>> =
            params.iter().map(|&ty| self.param_type(ty)).collect();
        llvm_params.push(pointer.into());
        let fn_ty = match result_ty {
            Type::Void => self.context.void_type().fn_type(&llvm_params, false),
            ty => self.llvm_type(ty).fn_type(&llvm_params, false),
        };

        self.used(so_far);
        let call = self
            .builder
            .build_indirect_call(fn_ty, fn_ptr, &values, "")?;
        for (_, argument, _) in lent {
            self.take_back(argument)?;
        }
        Ok(call.try_as_basic_value().basic())
    }
}
