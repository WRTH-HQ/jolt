//! DWARF debug metadata for source files, functions, locations, and variables.

use std::path::Path;

use inkwell::AddressSpace;
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::debug_info::{
    AsDIScope, DICompileUnit, DIFile, DIFlags, DIFlagsConstants, DILocation, DIScope, DIType,
    DWARFEmissionKind, DWARFSourceLanguage, DebugInfoBuilder, debug_metadata_version,
};
use inkwell::module::{FlagBehavior, Module};
use inkwell::values::{FunctionValue, PointerValue};

use jolt_sema::pipeline::Parts;
use jolt_sema::types::{Integer, Type};
use jolt_syntax::source::SourceFile;

const DW_ATE_BOOLEAN: u32 = 0x02;
const DW_ATE_FLOAT: u32 = 0x04;
const DW_ATE_SIGNED: u32 = 0x05;
const DW_ATE_UNSIGNED: u32 = 0x07;

struct FileSegment<'ctx> {
    start: u32,
    start_line: usize,
    file: DIFile<'ctx>,
}

#[derive(Clone, Copy)]
pub(super) struct ActiveScope<'ctx> {
    scope: DIScope<'ctx>,
    file: DIFile<'ctx>,
}

pub(super) struct DebugInfo<'ctx> {
    context: &'ctx Context,
    builder: DebugInfoBuilder<'ctx>,
    _compile_unit: DICompileUnit<'ctx>,
    segments: Vec<FileSegment<'ctx>>,
    pointer_bits: u64,
    optimize: bool,
    current: Option<ActiveScope<'ctx>>,
}

pub(super) struct FunctionInfo<'a> {
    pub name: &'a str,
    pub offset: u32,
    pub return_ty: Type,
    pub param_tys: &'a [Type],
}

pub(super) struct LocalInfo<'ctx, 'a> {
    pub name: &'a str,
    pub offset: u32,
    pub place: PointerValue<'ctx>,
    pub ty: Type,
    pub arg_no: Option<u32>,
}

impl<'ctx> DebugInfo<'ctx> {
    pub(super) fn new(
        context: &'ctx Context,
        module: &Module<'ctx>,
        source: &SourceFile,
        parts: &Parts,
        pointer_bits: u64,
        optimize: bool,
    ) -> Self {
        let dwarf_version = context.i32_type().const_int(4, false);
        module.add_basic_value_flag("Dwarf Version", FlagBehavior::Warning, dwarf_version);
        let metadata_version = context
            .i32_type()
            .const_int(u64::from(debug_metadata_version()), false);
        module.add_basic_value_flag(
            "Debug Info Version",
            FlagBehavior::Warning,
            metadata_version,
        );

        let (directory, filename) = split_path(source.path());
        let (builder, compile_unit) = module.create_debug_info_builder(
            true,
            DWARFSourceLanguage::C,
            &filename,
            &directory,
            "jolt",
            optimize,
            "",
            0,
            "",
            DWARFEmissionKind::Full,
            0,
            false,
            false,
            "",
            "",
        );

        let mut segments = Vec::with_capacity(1 + parts.files.len() + parts.modules.len());
        segments.push(FileSegment {
            start: 0,
            start_line: 1,
            file: compile_unit.get_file(),
        });
        for &(start, ref imported) in &parts.files {
            let (dir, name) = split_path(imported.path());
            let file = builder.create_file(&name, &dir);
            segments.push(FileSegment {
                start,
                start_line: source.position(start).line,
                file,
            });
        }
        for &(name, start) in &parts.modules {
            let filename = if name.is_empty() {
                "std/core.jt".to_owned()
            } else {
                format!("{name}.jt")
            };
            let file = builder.create_file(&filename, ".");
            segments.push(FileSegment {
                start,
                start_line: source.position(start).line,
                file,
            });
        }

        Self {
            context,
            builder,
            _compile_unit: compile_unit,
            segments,
            pointer_bits,
            optimize,
            current: None,
        }
    }

    pub(super) fn enter_function(
        &mut self,
        ir_builder: &Builder<'ctx>,
        source: &SourceFile,
        function: FunctionValue<'ctx>,
        info: FunctionInfo<'_>,
    ) {
        let (file, line, column) = self.locate(source, info.offset);
        let return_di = self.di_type(info.return_ty);
        let param_di: Vec<DIType<'ctx>> = info
            .param_tys
            .iter()
            .filter_map(|&ty| self.di_type(ty))
            .collect();
        let subroutine =
            self.builder
                .create_subroutine_type(file, return_di, &param_di, DIFlags::ZERO);
        let linkage = function.get_name().to_str().ok();
        let subprogram = self.builder.create_function(
            file.as_debug_info_scope(),
            info.name,
            linkage,
            file,
            line,
            subroutine,
            true,
            true,
            line,
            DIFlags::ZERO,
            self.optimize,
        );
        function.set_subprogram(subprogram);
        let scope = subprogram.as_debug_info_scope();
        self.current = Some(ActiveScope { scope, file });
        let location = self
            .builder
            .create_debug_location(self.context, line, column, scope, None);
        ir_builder.set_current_debug_location(location);
    }

    pub(super) fn leave_function(&mut self, ir_builder: &Builder<'ctx>) {
        self.current = None;
        ir_builder.unset_current_debug_location();
    }

    pub(super) fn take_scope(&mut self) -> Option<ActiveScope<'ctx>> {
        self.current.take()
    }

    pub(super) fn restore_scope(&mut self, scope: Option<ActiveScope<'ctx>>) {
        self.current = scope;
    }

    pub(super) fn set_location(
        &self,
        ir_builder: &Builder<'ctx>,
        source: &SourceFile,
        offset: u32,
    ) {
        let Some(active) = self.current else {
            return;
        };
        let (file, line, column) = self.locate(source, offset);
        if file != active.file {
            return;
        }
        let location =
            self.builder
                .create_debug_location(self.context, line, column, active.scope, None);
        ir_builder.set_current_debug_location(location);
    }

    pub(super) fn declare_local(
        &self,
        ir_builder: &Builder<'ctx>,
        source: &SourceFile,
        local: LocalInfo<'ctx, '_>,
    ) {
        let Some(active) = self.current else {
            return;
        };
        let Some(block) = ir_builder.get_insert_block() else {
            return;
        };
        if block.get_terminator().is_some() {
            return;
        }
        let Some(di_ty) = self.di_type(local.ty) else {
            return;
        };
        let (file, line, column) = self.locate(source, local.offset);
        if file != active.file {
            return;
        }
        let variable = match local.arg_no {
            Some(arg_no) => self.builder.create_parameter_variable(
                active.scope,
                local.name,
                arg_no,
                file,
                line,
                di_ty,
                true,
                DIFlags::ZERO,
            ),
            None => self.builder.create_auto_variable(
                active.scope,
                local.name,
                file,
                line,
                di_ty,
                true,
                DIFlags::ZERO,
                0,
            ),
        };
        let location: DILocation<'ctx> =
            self.builder
                .create_debug_location(self.context, line, column, active.scope, None);
        self.builder
            .insert_declare_at_end(local.place, Some(variable), None, location, block);
    }

    pub(super) fn finalize(&self) {
        self.builder.finalize();
    }

    fn locate(&self, source: &SourceFile, offset: u32) -> (DIFile<'ctx>, u32, u32) {
        let clamped = offset.min(source.text().len() as u32);
        let index = self
            .segments
            .partition_point(|segment| segment.start <= clamped)
            .saturating_sub(1);
        let segment = &self.segments[index];
        let position = source.position(clamped);
        let line = position.line.saturating_sub(segment.start_line) + 1;
        (segment.file, line as u32, position.column as u32)
    }

    fn di_type(&self, ty: Type) -> Option<DIType<'ctx>> {
        let basic = |name: &str, bits: u64, encoding: u32| {
            self.builder
                .create_basic_type(name, bits, encoding, DIFlags::ZERO)
                .ok()
                .map(|ty| ty.as_type())
        };
        match ty {
            Type::Number => basic("number", 64, DW_ATE_FLOAT),
            Type::F32 => basic("f32", 32, DW_ATE_FLOAT),
            Type::Boolean => basic("boolean", 8, DW_ATE_BOOLEAN),
            Type::Integer(integer) => match integer {
                Integer::I8 => basic("i8", 8, DW_ATE_SIGNED),
                Integer::I16 => basic("i16", 16, DW_ATE_SIGNED),
                Integer::I32 => basic("i32", 32, DW_ATE_SIGNED),
                Integer::I64 => basic("i64", 64, DW_ATE_SIGNED),
                Integer::Isize => basic("isize", self.pointer_bits, DW_ATE_SIGNED),
                Integer::U8 => basic("u8", 8, DW_ATE_UNSIGNED),
                Integer::U16 => basic("u16", 16, DW_ATE_UNSIGNED),
                Integer::U32 => basic("u32", 32, DW_ATE_UNSIGNED),
                Integer::U64 => basic("u64", 64, DW_ATE_UNSIGNED),
                Integer::Usize => basic("usize", self.pointer_bits, DW_ATE_UNSIGNED),
            },
            Type::Pointer(_) => {
                let pointee = basic("u8", 8, DW_ATE_UNSIGNED)?;
                Some(
                    self.builder
                        .create_pointer_type(
                            "Pointer",
                            pointee,
                            self.pointer_bits,
                            self.pointer_bits as u32,
                            AddressSpace::default(),
                        )
                        .as_type(),
                )
            }
            _ => None,
        }
    }
}

fn split_path(path: &str) -> (String, String) {
    let as_path = Path::new(path);
    let filename = as_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
        .to_owned();
    let directory = as_path
        .parent()
        .and_then(|parent| parent.to_str())
        .filter(|parent| !parent.is_empty())
        .unwrap_or(".")
        .to_owned();
    (directory, filename)
}
