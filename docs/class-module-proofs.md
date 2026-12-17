# The class modules' proofs

[The chapter 9 page](chapter-9-proofs.md) lists the fourteen proofs about chapter 9. These are the
other seventy-eight, about the class modules. Each holds for every input up to the bound it names.
The boot keyboard's and the hub's are in `src/verification.rs`, the bulk-only transaction's in
`src/mass_storage/transaction/verification.rs`, the audio class's in `src/audio/verification.rs`,
and each other later module's in a `verification` module at the end of its own file.

Two are about the boot keyboard's interface match:

- `the_boot_keyboard_match_is_total_and_accepts_only_an_interrupt_in`: for every configuration of
  up to 25 bytes, `find_boot_keyboard` never panics, and what it accepts is an interrupt `IN`
  endpoint numbered above zero.
- `two_boot_keyboard_interfaces_are_matched_as_two`: the same fixed 41-byte shape, with every
  `wTotalLength` up to 41 and the buffer cut at every length. The match answers only an endpoint of
  a boot keyboard interface at alternate setting 0, and a refusal names a boot interface the
  configuration holds. The match refuses a buffer shorter than its `wTotalLength` as
  `DescriptorError::Incomplete`.

Two are about the boot report:

- `two_reports_produce_a_bounded_number_of_events`: for every pair of eight-byte reports,
  `changes` yields at most twenty changes.
- `two_reports_produce_their_events_in_order`: for every pair of reports, modifiers come first in
  bit order, one event for each modifier whose held state changed. A report holds a modifier when
  byte 0 sets its bit or a key slot carries its usage. Releases follow, then presses, each naming a
  usage other than a modifier held in exactly one of the two reports.

One is about the boot keyboard's lights:

- `the_lights_report_sets_one_bit_for_each_light`: for every combination of the five lights,
  `Lights::to_le_bytes` sets the bit of each light that is lit and no other. For every interface
  number, `set_lights` builds the eight bytes Human Interface Device (HID) 1.11 section 7.2.2
  gives.

Twelve are about the hub:

- `the_hub_parsers_are_total`: for every byte string of up to 39 bytes, the hub descriptor, port
  status and hub status parsers never panic. 39 bytes holds the descriptor of a hub of 255 ports.
- `the_super_speed_hub_parsers_are_total`: for every byte string of up to 39 bytes, the Universal
  Serial Bus (USB) 3 hub descriptor and port status parsers never panic. 39 bytes holds the
  twelve-byte descriptor and a tail the parser ignores, and it reads a hub of 15 ports whole.
  A parsed descriptor keeps its port count within 15, and `power_switching()` answers
  `Some(Ganged)` for `00`, `Some(Individual)` for `01` and `None` for the reserved `1X`.
- `the_two_port_layouts_answer_the_four_questions_from_the_same_bits`: for every four-byte reply
  both port status parsers accept, the two types answer connected, enabled, over-current and
  resetting alike. Flipping bit 0, 1, 3 or 4 in a word both accept changes that one answer and no
  other, on both types.
- `the_status_change_bitmap_names_no_port_past_the_count`: for every hub of up to 15 ports and
  every bitmap of up to 3 bytes, the bitmap reader names no port past the hub's port count. It
  names the hub and the ports in ascending order, each once, and names every bit set in the bitmap.
- `the_hub_match_is_total_and_accepts_only_an_interrupt_in`: for every configuration of up to 25
  bytes, `find_hub` never panics, and what it accepts is an interrupt `IN` endpoint numbered above
  zero with room for a bitmap.
- `the_super_speed_hub_match_accepts_only_a_protocol_three_hub`: for every device class, subclass
  and protocol byte with a fixed valid 31-byte configuration, `find_super_speed_hub` never panics
  and answers `Ok` exactly for class 9, subclass 0 and protocol 3. Every `Ok` names an interrupt
  `IN` endpoint above zero with room for a bitmap. A hub of class 9 and subclass 0 whose protocol
  is not 3 answers `HubError::NotSuperSpeedHub { protocol }`.
- `a_hub_port_step_is_total_and_stays_in_bounds`: from every stage the port plan can stand in, and
  for every reply of up to 4 bytes, one step of `HighSpeedPortConnection` never panics. Its
  debounce and reset times never pass their timeouts and stay whole multiples of their step. It
  clears a change
  bit only when the port reported it, and every request goes to its own port. It resets a port
  only after a status read showed a device connected to a powered port. By induction every run of
  the plan stays in bounds. The harness does not prove that a run ends, since a hub may report a
  new connection during each reset.
- `a_super_speed_port_step_is_total_and_stays_in_bounds`: the same for a USB 3 port, from every
  stage its plan can stand in and for every reply of up to four bytes. Its warm-reset and reset
  times stay in bounds, it clears a change bit only when the port reported it, and a warm reset
  follows only a connected, powered port. By induction every run stays in bounds.
- `every_super_speed_port_power_request_names_a_port_of_the_hub`: for every port count from 1 to
  15, `power_on_all_super_speed_ports` yields exactly that many requests in order; each names its
  port in `wIndex`, sets `PORT_POWER` (8), and is a zero-length class `SET_FEATURE`.
- `only_a_link_state_the_request_can_set_is_built`: for every nonzero port and each of the twelve
  `LinkState` values, `set_port_link_state` answers `Some` exactly for U0, U1, U2, U3, Disabled,
  ReceiveDetect and ComplianceMode and `None` for Inactive, Polling, Recovery, HotReset and
  Loopback; each `Some` puts the state's code in the high byte of `wIndex` and the port in the low.
- `the_tt_buffer_request_places_each_field_at_its_bits`: for every device address of up to 127,
  every endpoint number in either direction, both transfer types `CLEAR_TT_BUFFER` defines, and
  every port, `clear_transaction_translator_buffer` places the endpoint number, address, type and
  direction where USB 2.0 Table 11-18 puts them and leaves the reserved bits zero.
- `the_tt_reset_and_state_requests_place_their_port_and_length`: for every nonzero port and every
  length, `reset_transaction_translator` and `get_transaction_translator_state` carry the port in
  `wIndex`, `RESET_TT` has zero `wValue` and length, and `GET_TT_STATE` has zero flags and the
  length the caller asked for.

Two are about the boot mouse, in `src/boot_mouse.rs`:

- `the_boot_mouse_match_is_total_and_accepts_only_an_interrupt_in`: for every configuration of up
  to 25 bytes, `find_boot_mouse` never panics, and what it accepts is an interrupt `IN` endpoint
  numbered above zero, at least three bytes wide.
- `the_mouse_report_parser_is_total_and_reads_the_first_three_bytes`: for every buffer of up to
  eight bytes, `BootReport::parse` never panics, accepts exactly the buffers of three bytes or
  more, and reads the buttons, X and Y from bytes 0, 1 and 2.

Six are about mass storage. The first four are in `src/mass_storage.rs`:

- `the_mass_storage_match_is_total_and_accepts_only_two_bulk_endpoints`: for every configuration
  of up to 32 bytes, `find_mass_storage` never panics, and what it accepts is one bulk `IN` and
  one bulk `OUT` endpoint, each numbered above zero with packets of at least a byte.
- `the_command_block_wrapper_is_built_exactly_as_section_five_one_lays_it_out`: for every tag,
  transfer length, direction and logical unit, and every command block of up to 17 bytes,
  `CommandBlockWrapper::new` never panics. It accepts exactly the blocks of 1 to 16 bytes, names
  the length it refuses, and `to_le_bytes` puts every field where the transport puts it.
- `the_highest_logical_unit_reader_is_total_and_accepts_only_one_byte_up_to_fifteen`: for every
  reply of up to two bytes, `highest_logical_unit` never panics. It accepts exactly one byte of at
  most 15 and answers that byte, and a refusal names the length or the byte.
- `the_status_check_is_total_and_accepts_only_valid_meaningful_answers`: for every command and
  every reply of up to 14 bytes, `check_status` never panics. It accepts only 13 bytes with the
  status signature and the command's tag, whose residue is within the transfer unless the status
  is a phase error.

The last two are about the bulk-only transaction, in `src/mass_storage/transaction/verification.rs`.
Each drives `BulkOnlyTransaction` for every tag, transfer length and direction, every set of
`WireTolerances`, and every sequence of completions: a transfer of any count, a stall, a failure,
or a status reply of up to 14 bytes the solver chooses.

- `the_transaction_is_total_and_done_within_the_maximum_actions`: the machine never panics,
  finishes after at most `MAXIMUM_TRANSACTION_ACTIONS` (nine) completions, and then answers the
  same to every completion.
- `every_action_is_one_the_transport_allows_at_that_point`: the first action sends exactly the
  wrapper's bytes, and only the first does. The data stage comes only second, only for a command
  with data, with the wrapper's length and direction. A clear after the data stage clears that
  stage's endpoint, and one after a status read clears bulk `IN`. It reads the status at most twice.
  Reset recovery runs at most once, with no status read in it, as the class reset, a clear of bulk
  `IN` and a clear of bulk `OUT` in that order, then the end. A passed or failed outcome comes only right after a status reply, with
  a residue within the length.

Nine are about any human interface device: seven in `src/human_interface_device.rs`, and the last
two, about the values in a report, in `src/human_interface_device/report_values.rs`:

- `the_human_interface_device_match_is_total_and_accepts_only_an_interrupt_in`: for every
  34-byte configuration laid out as a configuration, an interface, a class descriptor and an
  endpoint, with every other byte any value, and every prefix of one,
  `find_human_interface_device` never panics. What it accepts is an interrupt `IN` endpoint
  numbered above zero with packets of at least a byte, beneath an interface whose report
  descriptor is at least a byte long.
- `the_item_reader_is_total_and_tiles_the_descriptor`: for every report descriptor of up to eight
  bytes, `items` never panics and each item starts where the last ended. A short item carries 0, 1,
  2 or 4 bytes, and a read without a refusal ends at the last byte.
- `the_main_item_parser_is_total_and_accepts_only_balanced_collections`: from any collection
  depth, saved state count, report id and logical minimum within the parser's bounds, any count of
  usages waiting and any `Usage Minimum` waiting for its maximum, one more short item with any
  prefix and data never panics. It refuses and stops, opens one collection, closes one that is
  open, yields a field, or reaches the end, which it accepts only with no collection open. It
  accepts no main item while a range is open. The parser starts with none open, so by induction it
  never closes a collection it did not open and closes every one it opened in a descriptor it
  accepts.
- `a_broken_usage_range_is_refused_where_it_breaks`: for any three local items, each a `Usage`,
  `Usage Minimum` or `Usage Maximum` with a value up to 2, before an `Input`, the parser accepts
  the field exactly when a model that pairs each minimum with the maximum after it does, and
  otherwise refuses with the model's variant at the model's offset. The accepted field counts the
  model's usages and keeps the three items.
- `a_field_yields_its_usages_in_item_order`: for any three such items the parser accepts, the
  usages are the model's list in order, `nth` lands on any one of them, and the count left is
  exact at every step.
- `the_report_layout_is_total_and_packs_each_report`: from any bit offset, kind, report ID, and
  report size and count, reading one `Input` field either yields a field of that report that
  starts at the step's offset and moves the offset by exactly its bits, or moves it by nothing.
  The first step starts at bit 0, so by induction every field of a report starts where the field
  before it ended. Fields of another report or kind take no room.
- `reading_a_field_never_leaves_the_report`: for any report of up to 12 bytes and any field of up
  to two values of at most 32 bits within 32 bits of the start, reading either refuses or yields
  exactly the field's count of values, after checking that the field's last bit is inside the
  report. Every value is read, so each byte read is a bounds check.
- `each_value_is_the_value_read_bit_by_bit`: for any six bytes of report data, after a report ID
  byte or with none, and any one-value field of 0 to 32 bits starting at any bit of the first two
  bytes, signed or not, the value equals the one a model reads a bit at a time, least significant
  bit first and sign-extended when the logical minimum is negative. The value starts at every
  shift 0 to 7 within its byte, so every width is read across every byte boundary it can cross.
  The values after a field's first are the next harness's.
- `every_later_value_is_the_value_read_bit_by_bit`: for any nine bytes of report data and any field
  of one to eight values, each 0 to 32 bits, that fits in the nine bytes from a first value at any
  bit of the first byte, signed or not, the reader yields this. At any index `i` below the count,
  the value equals the model's at `offset_bits + i * report_size_bits`, and the step leaves the
  reader exactly as one started at `i + 1`. At the count it yields nothing. The reader starts at
  index 0, so by induction every value it yields is the model's, and it yields `report_count` of
  them.

Three are about a serial port, in `src/communications_device.rs`:

- `the_serial_port_match_is_total_and_accepts_only_a_whole_pair`: for the 67-byte shape of a
  serial port, cut at every length, `find_abstract_control_model` never panics. It accepts only a
  serial protocol, the data interface the union names, and endpoints of the right type and
  direction.
- `the_line_coding_reader_is_total_and_round_trips`: for up to eight bytes, it accepts only seven
  bytes with defined codes and writes them back unchanged.
- `the_serial_state_reader_is_total_and_accepts_only_a_serial_state`: for up to 12 bytes, it
  accepts only a `SERIAL_STATE` notification with no reserved bit set.

Fourteen are about the vendor serial adapters, under `src/vendor_serial`. Four are about Future Technology Devices International (FTDI):

- `the_baud_divisor_is_total_and_matches_an232b_zero_five`: for every rate and either of FTDI's
  two clocks, the divisor arithmetic never panics, refuses only 0 and the rates above the
  generator, keeps the packed value within the two request words, and answers AN232B-05's table
  for its common rates.
- `the_line_settings_and_requests_are_laid_out_as_an232b_zero_five`: for every line setting, the
  data bits are in bits 3:0, the parity in bits 10:8, the stop bits in bits 13:11 and the break in
  bit 14. The baud request puts the divisor's low word in `wValue` and its upper bits in `wIndex`
  bit 8 with the interface in the low byte, and the control lines request sets both control
  masks.
- `the_status_reader_is_total_and_reads_the_two_leading_bytes`: for every transfer of up to eight
  bytes, `Status::parse` refuses only fewer than two bytes, answers the rest as data, and each
  modem or line bit reads its own bit. The line error covers the overrun, parity and framing bits
  and the receiver queue's error.
- `the_match_is_total_and_accepts_only_a_bulk_pair`: for every 32-byte configuration in one
  interface's shape with the vendor class fixed, and every prefix of it, `find` never panics, and
  what it accepts is a bulk `IN` and a bulk `OUT` endpoint, each numbered above 0 with packets of
  at least a byte.

Six are about CP210x:

- `the_divisor_is_total_and_matches_the_vendor_s_table`: for every rate, the divisor arithmetic
  never panics, refuses 0 and the rates above the generator, and answers 3,686,400 divided by the
  rate for the table's exact rates. AN205's mapping answers the published rate for each entry and
  the next entry's rate between them.
- `the_line_control_and_requests_are_laid_out_as_the_part_takes_them`: for every line setting,
  the data bits sit in bits 11:8, the parity in bits 6:4 and the stop bits in bits 3:0, and the
  value sets no other bit. Every request is a vendor request to the interface, with the interface
  in `wIndex`.
- `the_status_reader_is_total_and_reads_each_line`: for up to two bytes, `ModemStatus::parse`
  accepts only one byte with bits 3 and 2 clear, and each line reads its own bit.
- `the_flow_control_round_trips`: for every pair of control lines and both handshakes, the 16
  bytes parse back to the same four words, the handshake bits say what the block holds, and the
  XON and XOFF limits are 128 when the software handshake is on.
- `the_match_is_total_and_accepts_only_a_bulk_pair`: the same shape as FTDI's, on `find`.
- `the_line_settings_refuse_an_undefined_data_bit_count`: for every count, the shared
  `LineSettings` accepts exactly 5, 6, 7 and 8 and refuses every other count.

Four are about CH34x:

- `the_baud_divisor_is_total_and_reaches_the_published_rates`: for every rate, the arithmetic
  never panics, refuses only the rates outside the chip's range, and answers a prescaler from the
  datasheet's eight and a divisor from 2 to 256. The prescaler register carries the complement of
  the selector with bit 7 set, the divisor register 256 minus the divisor, and the arithmetic
  reaches each published rate within the vendor's 0.2 percent.
- `the_line_control_and_requests_are_laid_out_as_the_part_takes_them`: for every setting with one
  or two stop bits, the byte enables the receiver and transmitter, the data bits sit in bits 1:0,
  and the parity and stop bits occupy their own bits. The builder refuses 1.5 stop bits, and every
  request writes its register numbers in `wValue` and its values in `wIndex`.
- `the_status_reader_is_total_and_inverts_the_lines`: for every packet of up to eight bytes, the
  interrupt reader accepts four bytes or more and inverts byte 2's low nibble into the four lines,
  and the register reader accepts two bytes or more and inverts the first.
- `the_match_is_total_and_accepts_only_a_bulk_pair`: the same shape as FTDI's, on `find`.

Eight are about an Ethernet function, in `src/ethernet_device.rs`:

- `the_ecm_match_is_total_and_accepts_only_a_whole_function`: for the 94-byte shape of the Huawei
  E3372 in its Ethernet control model (ECM) mode, cut at every length, `find_ethernet_device` never panics. It accepts only
  a communications interface of class 2, subclass 6, whose union names it and whose data interface
  follows with a bulk `IN` and a bulk `OUT` endpoint in one alternate setting.
- `the_ncm_match_is_total_and_accepts_only_a_whole_function`: the same contract over the 94-byte
  shape of the Google Pixel 6a, whose interface association, network control model (NCM)
  functional descriptor and data
  interface alternate setting 1 its match must read.
- `the_ethernet_notifications_are_total_and_accept_only_their_own`: for up to 16 bytes, each of
  `NetworkConnection::parse` and `ConnectionSpeedChange::parse` accepts only its own notification,
  with the value and length ECM 1.2 sets, and reads every field from its own byte.
- `the_notification_walk_is_total_and_reads_each_whole_notification`: for every transfer of up to
  24 bytes, `notifications` never panics, reads each notification whole by its `wLength`, answers
  for it what `Notification::parse` answers, and ends with the refusal of a notification the
  transfer cuts short.
- `the_parameters_reader_is_total_and_reads_each_field`: for up to 28 bytes,
  `TransferBlockParameters::parse` accepts only 28 bytes that state 28, reads every field where
  NCM 1.0 table 7-3 puts it, and yields the layouts `BlockLayout::new` answers.
- `the_ethernet_networking_descriptor_reads_each_field`: for up to sixteen bytes whose type,
  subtype and declared length are the descriptor's, `EthernetNetworkingDescriptor::parse` never
  panics, reads every field from the offset ECM 1.2 table 3 gives it, and refuses only a buffer
  shorter than the declared length.
- `the_network_control_model_descriptor_reads_each_field`: the same contract over up to eight
  bytes, for the release and capabilities of NCM 1.0 table 6-2.
- `the_named_requests_are_laid_out_with_their_fields`: for every interface, statistic selector and
  transfer block format, each named request places its request type, request code, value, index and
  length where ECM 1.2 table 6 and NCM 1.0 table 7-2 put them.

Three are about the station address reader, the link and the packet filter, in `src/ethernet_device/networking.rs`:

- `the_station_mac_address_reader_is_total_and_accepts_only_twelve_hexadecimal_digits`: for every string
  descriptor of up to 40 bytes, with its `bLength` and every code-unit byte the solver's, and every
  prefix of one, neither `StringDescriptor::parse` nor `StationMacAddress::parse` panics. The reader
  accepts exactly the strings of twelve hexadecimal digits, in either case, and answers the six
  bytes they name. A concrete 26-byte descriptor opens the harness, so its accept path is not a
  premise the solver may never satisfy.
- `the_ethernet_link_folds_the_two_notifications_into_its_state`: for every sequence of four
  arbitrary notifications, `EthernetLink::apply` never panics, a `NETWORK_CONNECTION` sets the
  connection and clears both rates on a disconnect, and a `CONNECTION_SPEED_CHANGE` sets both rates
  without changing the connection. A concrete witness opens the harness.
- `the_packet_filter_is_total_and_accepts_only_the_five_packet_type_bits`: for every `u16`,
  `PacketFilter::from_bits` never panics, answers `Ok` only when no bit above `0x0010` is set and
  `Err` with the whole word otherwise, checking `to_bits`, `accepts`, `with` and `is_empty`.

Four are about a 16-bit transfer block, in `src/ethernet_device/transfer_block_16_bit.rs`:

- `the_transfer_header_round_trips`: for every sequence number, block length and pointer offset, the
  twelve bytes `TransferHeader16Bit::to_le_bytes` writes parse back to the same header, and it refuses
  a shorter string.
- `the_block_reader_is_total_and_accepts_only_inside_the_block`: for every 32-byte block, whose
  signatures and one pointer the harness fixes at 12 or 16, and every prefix of one,
  `TransferBlock16Bit::parse` never panics. Every datagram it answers starts after the transfer header,
  stays clear of its pointer, before it (as Linux's `f_ncm` lays a block out) or after, and ends
  inside the block's own length. The walk that keeps a datagram clear of every pointer in the chain
  is stubbed here with what the next harness proves of it, so this proof does not unwind it.
- `a_datagram_is_clear_of_every_pointer_in_the_chain`: for every 48-byte block whose chain of one
  or two datagram pointers the reader accepts, and every datagram after the transfer
  header and inside the block, `clear_of_pointers` never panics and accepts the datagram exactly
  when it shares no byte with any pointer in the chain.
- `the_block_builder_lays_out_a_block_the_reader_accepts`: `BlockLayout::new` accepts exactly the
  divisors, remainders and pointer alignments NCM 1.0 allows. For every sequence number and layout
  up to 16, `build_transfer_block_16_bit` never panics on a four-byte frame in a 64-byte buffer, and the
  block it builds parses back with the same sequence number and the frame, each where the layout
  asks.

Twelve are about an audio function, in `src/audio/verification.rs`. The first eleven prove each descriptor
parser total in both versions where the layouts differ, over a byte string of up to its bound:
the control header, the input and output terminals, the feature, mixer and selector units, the
clock source and selector, the streaming general descriptor, the audio format and the class-specific
streaming endpoint. Each reads its fields from the bytes its specification lays them at, and each
accepts only its own descriptor type, subtype and a length that holds it.

- `the_audio_control_header_reader_is_total`: for up to 16 bytes, a version 1.0 collection fits its
  descriptor, and a version 2.0 header reads its category and controls.
- `the_input_terminal_reader_is_total` and `the_output_terminal_reader_is_total`: for up to 20 and
  16 bytes, the type, ID, channels and clock source come from their fields.
- `the_feature_unit_reader_is_total`: for up to 40 bytes, the control size each version lays out
  divides the fields into whole channels.
- `the_mixer_unit_reader_is_total`: for up to 40 bytes, the sources fit the descriptor and the
  channel count and configuration come from their fields.
- `the_selector_unit_reader_is_total` and `the_clock_selector_reader_is_total`: for up to 32
  bytes, each source fits and the ID and controls come from their bytes.
- `the_clock_source_reader_is_total`: for up to 12 bytes, the clock ID, attributes and controls
  come from their bytes.
- `the_streaming_general_reader_is_total`: for up to 20 bytes, the terminal link comes from its
  byte and, in version 2.0, the format type, format bits and channels do too.
- `the_audio_format_reader_is_total`: for up to 32 bytes, a version 1.0 Type I format carries each
  discrete rate or a continuous range whose minimum does not exceed its maximum, and a version 2.0
  format carries its subslot size and resolution.
- `the_streaming_endpoint_reader_is_total`: for up to 12 bytes, the attributes, controls, delay
  units and delay come from their bytes.

The twelfth is about the requests:

- `the_audio_requests_are_laid_out`: for every target, unit, channel, frequency and volume, the
  version 1.0 sampling frequency request goes to an endpoint in three bytes, the version 2.0 one to a clock
  source in four, and the mute and volume requests go to the feature unit with the channel in
  `wValue` and the unit in `wIndex`, in one and two bytes.

The audio function match is not proven here: a shape that reaches its streaming path is too slow
for the proof budget, so the fixtures of `tests/audio.rs` and the
`universal_serial_bus_host_audio` fuzz target reach it instead.
