# frozen_string_literal: true

module __NAMESPACE__
  # @api private
  module Internal
    # The entries of a generated plan, which has one entry per line. A call to
    # one operation needs a few of the thousands of entries, so an entry is
    # parsed when it is first used, and the others stay text.
    class Rows
      include Enumerable

      attr_reader :length

      def initialize(lines, first, length, &read)
        @lines, @first, @length, @read, @entries = lines, first, length, read, {}
      end

      def fetch(index)
        raise IndexError, "no entry #{index}" unless index.between?(0, @length - 1)

        @entries[index] ||= @read.call(@lines[@first + index].delete_suffix(','))
      end
      alias [] fetch

      def each
        return to_enum(:each) unless block_given?

        @length.times { |index| yield fetch(index) }
      end
    end

    module_function

    # Reads a plan file of this package: an ordinary JSON object with a member
    # per line, where the entries of a long array have lines of their own.
    # `readers` has the function that reads an entry of such an array.
    def read_plan(name, readers = {})
      lines = ::File.read(::File.join(__dir__, name), encoding: 'UTF-8').split("\n")
      document, at = {}, 1
      until lines[at] == '}'
        line = lines[at]
        at += 1
        if line.end_with?('[')
          first = at
          at += 1 until lines[at].start_with?(']')
          member = metadata(line.delete_suffix(':['))
          document[member] = Rows.new(lines, first, at - first, &readers.fetch(member) { method(:metadata) })
          at += 1
        else
          document.update(freeze_tree(metadata("{#{line.delete_suffix(',')}}")))
        end
      end
      document.freeze
    end

    # The validation program of this package. The generator checked it, so only
    # a program from a caller goes through ProgramGuard.
    def shipped_program
      read_plan('validation-program.json', 'nodes' => method(:read_node), 'roots' => ->(text) { freeze_tree(metadata(text)) })
    end

    def read_node(text)
      node = metadata(text)
      # Literal operands keep their exact numbers; the others are indices.
      node.fetch('checks').each do |check|
        case check['op']
        when 'const' then check['value'] = exact_numbers(check['value'])
        when 'enum' then exact_numbers(check['values'])
        end
      end
      freeze_tree(node)
    end

    # How native values and wire values correspond, for each schema and for
    # each part and header class.
    def native_plan
      read_plan('native-plan.json', 'shapes' => method(:read_shape), 'records' => method(:read_record))
    end

    def read_shape(text)
      shape = ::JSON.parse(text, symbolize_names: true)
      return if shape.nil? # a schema that has no codec

      shape[:kind] = shape[:kind].to_sym
      shape[:extras] = shape[:extras].to_sym if shape[:extras].instance_of?(String)
      freeze_tree(shape)
    end

    def read_record(text)
      record = metadata(text)
      {
        class: Models.const_get(record.fetch('class'), false), kind: record.fetch('kind').to_sym,
        wire: freeze_tree(exact_numbers(record.fetch('wire'))), additional: record.fetch('additional'),
        fields: freeze_tree(record.fetch('fields').map { |field| field.transform_keys(&:to_sym) })
      }.freeze
    end

    def record(key) = NATIVE.fetch('records').fetch(RECORDS.fetch(key))

    # One operation of the client, with its wire plan.
    def operation(index)
      OPERATIONS.fetch(index).merge(wire: PROTOCOL.operation(index))
    end

    # The protocol plan. It states repeated parts once, and an entry refers to
    # earlier entries by number. A part is put back when it is first used, and
    # is the same frozen object wherever it occurs.
    class Protocol
      def initialize(document)
        @document, @key, @parts, @operations = document, document.fetch('key'), {}, {}
      end

      def operation(index)
        @operations[index] ||= part(@document.fetch('operations').fetch(index))
      end

      private

      def part(value)
        case value
        when Hash
          index = value[@key]
          return @parts[index] ||= part(@document.fetch('shared').fetch(index)) if index

          value.transform_values { |child| part(child) }.freeze
        when Array then value.map { |child| part(child) }.freeze
        when Integer then JsonNumber.new(value.to_s)
        else value.freeze
        end
      end
    end
  end
end
