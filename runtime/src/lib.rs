//! The code every Jolt program is linked with.
//!
//! The compiler builds this crate into a static library and keeps it inside
//! the `jolt` tool. Compiled programs call the `jolt_` functions; nothing
//! else here is visible to them.

mod array;
mod box_mem;
mod bug;
mod closure;
mod console;
mod crypto;
mod fs;
mod hash;
mod integer;
mod io;
mod isolate;
mod json;
mod math;
mod mem;
mod memory;
mod net;
mod number;
mod number_text;
mod process;
mod random;
mod regex;
mod shared;
mod show;
mod string;
mod string_method;
mod task;
mod test;
mod tls;

pub use array::{
    jolt_array_elements, jolt_array_emptied, jolt_array_grow, jolt_array_grow_front,
    jolt_array_length, jolt_array_order, jolt_array_range, jolt_array_release, jolt_array_reorder,
    jolt_array_retain, jolt_array_reverse, jolt_array_shift, jolt_array_shrink,
    jolt_array_sort_strings, jolt_array_with_capacity,
};
pub use box_mem::{jolt_box_new, jolt_box_release, jolt_box_retain};
pub use bug::jolt_bug;
pub use closure::{jolt_closure_new, jolt_closure_release, jolt_closure_retain};
pub use console::{
    jolt_console_begin, jolt_console_log_boolean, jolt_console_log_end, jolt_console_log_f32,
    jolt_console_log_integer, jolt_console_log_number, jolt_console_log_shown,
    jolt_console_log_space, jolt_console_log_string, jolt_console_log_unsigned,
};
pub use hash::{jolt_hash_both, jolt_hash_integer, jolt_hash_number, jolt_hash_string};
pub use integer::jolt_integer_power;
pub use isolate::jolt_isolate_run;
pub use json::{
    jolt_json_begin_array, jolt_json_begin_object, jolt_json_has_error, jolt_json_next_element,
    jolt_json_next_key, jolt_json_next_key_opt, jolt_json_peek_kind, jolt_json_read_bool,
    jolt_json_read_bool_val, jolt_json_read_i64, jolt_json_read_null, jolt_json_read_number,
    jolt_json_read_number_val, jolt_json_read_string, jolt_json_read_string_opt,
    jolt_json_read_u64, jolt_json_reader_eof, jolt_json_reader_error,
    jolt_json_reader_error_offset, jolt_json_reader_free, jolt_json_reader_new,
    jolt_json_set_error, jolt_json_skip_value, jolt_json_write_bool, jolt_json_write_i64,
    jolt_json_write_null, jolt_json_write_number, jolt_json_write_raw, jolt_json_write_string,
    jolt_json_write_u64, jolt_json_writer_finish, jolt_json_writer_new,
};
pub use mem::{jolt_mem_alloc, jolt_mem_free, jolt_mem_realloc};
pub use memory::jolt_end;
pub use number::jolt_number_power;

/// A number as the text a program joins to a string. The compiler writes
/// the same text where it works a value out itself.
pub fn number_text(value: f64) -> String {
    number::text(value)
}
pub use crypto::{
    jolt_crypto_error, jolt_crypto_from_base64, jolt_crypto_from_hex, jolt_crypto_has_error,
    jolt_crypto_hmac_sha256_bytes, jolt_crypto_hmac_sha256_hex, jolt_crypto_random_bytes,
    jolt_crypto_sha256_bytes, jolt_crypto_sha256_hex, jolt_crypto_to_base64, jolt_crypto_to_hex,
};
pub use fs::{
    jolt_fs_create_dir, jolt_fs_error, jolt_fs_error_kind, jolt_fs_exists, jolt_fs_is_dir,
    jolt_fs_is_file, jolt_fs_read, jolt_fs_read_bytes, jolt_fs_readdir_close, jolt_fs_readdir_next,
    jolt_fs_readdir_open, jolt_fs_remove_dir, jolt_fs_remove_file, jolt_fs_write,
    jolt_fs_write_bytes,
};
pub use io::{
    jolt_io_decode_utf8, jolt_io_encode_utf8, jolt_io_error, jolt_io_error_kind, jolt_io_read_all,
    jolt_io_read_all_bytes, jolt_io_read_line, jolt_io_write_stderr, jolt_io_write_stdout,
};
pub use math::{
    jolt_math_acos, jolt_math_asin, jolt_math_atan, jolt_math_atan2, jolt_math_cbrt,
    jolt_math_hypot, jolt_math_round, jolt_math_sign, jolt_math_tan,
};
pub use net::{
    jolt_net_accept_async, jolt_net_connect_async, jolt_net_listen_async, jolt_net_listener_close,
    jolt_net_listener_error, jolt_net_listener_error_kind, jolt_net_listener_ok,
    jolt_net_listener_port, jolt_net_peer_addr, jolt_net_read_async, jolt_net_read_bytes_async,
    jolt_net_set_read_timeout, jolt_net_set_write_timeout, jolt_net_stream_close,
    jolt_net_stream_error, jolt_net_stream_error_kind, jolt_net_stream_ok, jolt_net_write_async,
    jolt_net_write_bytes_async,
};
pub use number_text::{
    jolt_f32_parse, jolt_integer_parse, jolt_number_fixed, jolt_number_is_integer,
    jolt_number_parse,
};
pub use process::{
    jolt_os_argument, jolt_os_exit, jolt_os_variable, jolt_proc_arg, jolt_proc_current_dir,
    jolt_proc_cwd, jolt_proc_env, jolt_proc_error, jolt_proc_error_kind, jolt_proc_free,
    jolt_proc_new, jolt_proc_pid, jolt_proc_run, jolt_proc_status, jolt_proc_stderr,
    jolt_proc_stdout,
};
pub use random::jolt_random_next;
pub use regex::{
    jolt_regex_compile, jolt_regex_error, jolt_regex_find_all_free, jolt_regex_find_all_get,
    jolt_regex_find_all_len, jolt_regex_find_all_open, jolt_regex_free, jolt_regex_match,
    jolt_regex_match_end, jolt_regex_match_free, jolt_regex_match_group,
    jolt_regex_match_group_count, jolt_regex_match_start, jolt_regex_match_text,
    jolt_regex_replace, jolt_regex_test,
};
pub use shared::{
    jolt_shared_inside, jolt_shared_lock, jolt_shared_new, jolt_shared_release, jolt_shared_retain,
    jolt_shared_unlock, jolt_shared_weak, jolt_weak_deref, jolt_weak_release, jolt_weak_retain,
};
pub use show::{
    Shown, jolt_shown_add_boolean, jolt_shown_add_f32, jolt_shown_add_integer, jolt_shown_add_null,
    jolt_shown_add_number, jolt_shown_add_string, jolt_shown_add_unsigned, jolt_shown_arrow,
    jolt_shown_class, jolt_shown_close, jolt_shown_field, jolt_shown_new, jolt_shown_open,
    jolt_shown_open_array, jolt_shown_open_call, jolt_shown_open_collection,
};
pub use string::{
    JoltString, Text, jolt_string_compare, jolt_string_equal, jolt_string_own, jolt_string_release,
    jolt_string_retain, jolt_text_add_boolean, jolt_text_add_f32, jolt_text_add_integer,
    jolt_text_add_number, jolt_text_add_string, jolt_text_add_unsigned, jolt_text_drop,
    jolt_text_finish, jolt_text_new,
};
pub use string_method::{
    jolt_string_cased, jolt_string_char_at, jolt_string_ends_with, jolt_string_first,
    jolt_string_includes, jolt_string_index_of, jolt_string_is_position, jolt_string_last_index_of,
    jolt_string_pad, jolt_string_repeat, jolt_string_replace, jolt_string_slice,
    jolt_string_split_next, jolt_string_starts_with, jolt_string_step, jolt_string_trim,
};
pub use task::{
    jolt_abort_aborted, jolt_abort_new, jolt_abort_reason, jolt_abort_release, jolt_abort_retain,
    jolt_abort_trigger, jolt_abort_wait, jolt_channel_close, jolt_channel_closed, jolt_channel_new,
    jolt_channel_receive, jolt_channel_release, jolt_channel_retain, jolt_channel_send,
    jolt_task_await, jolt_task_begin, jolt_task_done, jolt_task_finished, jolt_task_free,
    jolt_task_holds_value, jolt_task_isolate, jolt_task_later, jolt_task_release, jolt_task_room,
    jolt_task_take, jolt_tasks_code, jolt_tasks_group, jolt_tasks_run, jolt_taskset_add,
    jolt_taskset_join, jolt_taskset_new, jolt_taskset_release, jolt_time_monotonic_ms,
    jolt_time_now_ms, jolt_time_sleep,
};
pub use test::{jolt_test_end, jolt_test_fail, jolt_test_start};
pub use tls::{jolt_tls_close, jolt_tls_exchange_async, jolt_tls_ok, jolt_tls_payload};
