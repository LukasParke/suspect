# frozen_string_literal: true

module __NAMESPACE__
  # @api private
  module Internal
    module_function

    # The quick checks of this package's own program, or nil if its budgets are small.
    def shipped_checks
      return @shipped_checks if defined?(@shipped_checks)
      @shipped_checks = QuickChecks.ample?(PROGRAM.fetch('limits')) ? QuickChecks.new(PROGRAM.fetch('nodes')) : nil
    end

    # A quick yes-or-no check, to accept a value that matches its schema.
    #
    # The full engine keeps findings, paths, evaluated locations and exact budgets
    # for each step. Most values match, and then nobody reads any of that. So each
    # schema is first turned into lambdas that only answer whether a value matches.
    # A caller takes "yes" from here. For any other answer it runs the full engine
    # from the start, so findings, messages and failures always come from there.
    #
    # A schema is compiled when a value first reaches it. `Undecided` means that
    # only the full engine can answer: the schema needs evaluated locations or a
    # dynamic scope, or a budget ran out.
    #
    # The visits counted here are fewer than the steps of the full engine. A
    # package that was generated with a small budget wants those steps counted, so
    # it always uses the full engine.
    class QuickChecks
      # The quick check has no answer for this schema or value.
      class Undecided < StandardError; end

      # A number this short is compared as a native Integer.
      SHORT = 300
      WHOLE = /\A-?[0-9]+\z/.freeze
      OPERATIONS = %w[
        type always enum const bound count pattern required dependentRequired properties additionalProperties
        additionalPropertiesWithPatterns patternProperties propertyNames items prefixItems contains ref allOf
        anyOf oneOf not if dependentSchemas multipleOf uniqueItems
      ].to_h { |op| [op, :"op_#{op}"] }.freeze

      # With smaller budgets than these, each step and each digit counts.
      def self.ample?(limits)
        limits.values_at('maxEvaluationSteps', 'maxEqualitySteps').min >= 1 << 20 && limits.fetch('maxNumberBytes') >= SHORT
      end

      def initialize(nodes)
        @nodes, @tests = nodes, {}
      end

      # @return [Proc] answers whether a value matches the schema at this place
      def [](index)
        @tests[index] ||= node(@nodes.fetch(index))
      end

      private

      def node(node)
        # A type test is cheap and rejects most wrong branches, so it goes first.
        first, rest = node.fetch('checks').partition { |check| check['op'] == 'type' }
        tests = (first + rest).map { |check| test(check, node) }
        case tests.length
        when 0 then ->(_value, _run) { true }
        when 1 then tests.first
        when 2
          one, two = tests
          ->(value, run) { one.call(value, run) && two.call(value, run) }
        else ->(value, run) { tests.all? { |test| test.call(value, run) } }
        end
      end

      def test(check, node)
        method = OPERATIONS[check['op']]
        method ? send(method, check, node) : ->(_value, _run) { raise Undecided }
      end

      def native(value) = Internal.metadata_integer(value)

      # The value of a number in plain integer notation, or nil for other notations.
      def whole(number)
        return number if number.instance_of?(Integer)
        token = number.instance_of?(JsonNumber) ? number.token : number
        token.to_i if token.bytesize <= SHORT && WHOLE.match?(token)
      end

      def number?(value) = value.instance_of?(JsonNumber) || value.instance_of?(Integer)

      # The full engine's own step for one check. It needs no other schema.
      def exact(check) = ->(value, run) { run.scalar(check, value, '') }
      def op_multipleOf(check, _node) = exact(check)
      def op_uniqueItems(check, _node) = exact(check)

      def op_type(check, _node)
        types = check.fetch('types')
        if types.include?('integer') && !types.include?('number')
          others = types - ['integer']
          return lambda do |value, run|
            if value.instance_of?(JsonNumber)
              token = value.token
              token.bytesize <= SHORT && WHOLE.match?(token) || run.scalar(check, value, '')
            else
              value.instance_of?(Integer) ? run.scalar(check, value, '') : others.include?(Internal.json_kind(value))
            end
          end
        end
        case types
        when ['string'] then ->(value, _run) { value.instance_of?(String) }
        when ['object'] then ->(value, _run) { value.instance_of?(Hash) }
        when ['array'] then ->(value, _run) { value.instance_of?(Array) }
        when ['number'] then ->(value, _run) { number?(value) }
        when ['boolean'] then ->(value, _run) { value.equal?(true) || value.equal?(false) }
        else ->(value, _run) { types.include?(Internal.json_kind(value)) }
        end
      end

      def op_always(check, _node)
        answer = check.fetch('value').equal?(true)
        ->(_value, _run) { answer }
      end

      def op_enum(check, _node) = literals(check, check.fetch('values'))
      def op_const(check, _node) = literals(check, [check.fetch('value')])

      def literals(check, values)
        plain = values.select { |value| plain?(value) }
        known, only_plain = plain.to_h { |value| [value, true] }.freeze, plain.length == values.length
        ->(value, run) { plain?(value) ? known.key?(value) : !only_plain && run.scalar(check, value, '') }
      end

      def plain?(value) = value.instance_of?(String) || value.nil? || value.equal?(true) || value.equal?(false)

      def op_bound(check, _node)
        limit, maximum, exclusive = whole(check.fetch('value')), check.fetch('maximum'), check.fetch('exclusive')
        lambda do |value, run|
          next true unless number?(value)
          number = whole(value)
          next run.scalar(check, value, '') if number.nil? || limit.nil?
          next !exclusive if number == limit
          maximum ? number < limit : number > limit
        end
      end

      def op_count(check, _node)
        limit, maximum = whole(check.fetch('value')), check.fetch('maximum')
        native = {'string' => String, 'array' => Array, 'object' => Hash}.fetch(check.fetch('target'))
        lambda do |value, run|
          next true unless value.instance_of?(native)
          next run.scalar(check, value, '') if limit.nil?
          maximum ? value.length <= limit : value.length >= limit
        end
      end

      def op_pattern(check, _node)
        program, source = check.fetch('program'), check.fetch('source')
        ->(value, run) { !value.instance_of?(String) || run.match_pattern?(program, value, source, '') }
      end

      def op_required(check, _node)
        names = check.fetch('names')
        ->(value, _run) { !value.instance_of?(Hash) || names.all? { |name| value.key?(name) } }
      end

      def op_dependentRequired(check, _node)
        groups = check.fetch('dependencies')
        lambda do |value, _run|
          !value.instance_of?(Hash) || groups.all? do |trigger, names|
            !value.key?(trigger) || names.all? { |name| value.key?(name) }
          end
        end
      end

      def op_properties(check, _node)
        targets = check.fetch('properties').to_h { |property| [property.fetch('name'), native(property.fetch('target'))] }
        lambda do |value, run|
          next true unless value.instance_of?(Hash)
          run.visit(value.length + 1)
          value.each do |name, item|
            target = targets[name]
            return false unless target.nil? || self[target].call(item, run)
          end
          true
        end
      end

      def op_additionalProperties(check, _node)
        declared, target = check.fetch('declared').to_h { |name| [name, true] }, native(check.fetch('target'))
        lambda do |value, run|
          next true unless value.instance_of?(Hash)
          run.visit(value.length + 1)
          test = self[target]
          value.each { |name, item| return false unless declared.key?(name) || test.call(item, run) }
          true
        end
      end

      def op_additionalPropertiesWithPatterns(check, node)
        declared, target, source = check.fetch('declared').to_h { |name| [name, true] }, native(check.fetch('target')), check.fetch('source')
        patterns = node.fetch('checks').select { |other| other['op'] == 'patternProperties' }.flat_map { |other| other.fetch('patterns') }
        lambda do |value, run|
          next true unless value.instance_of?(Hash)
          run.visit(value.length + 1)
          value.each do |name, item|
            next if declared.key?(name) || patterns.any? { |_, program, _| run.match_pattern?(program, name, source, '') }
            return false unless self[target].call(item, run)
          end
          true
        end
      end

      def op_patternProperties(check, _node)
        patterns, source = check.fetch('patterns').map { |_, program, target| [program, native(target)] }, check.fetch('source')
        lambda do |value, run|
          next true unless value.instance_of?(Hash)
          run.visit(value.length + 1)
          value.each do |name, item|
            patterns.each do |program, target|
              return false if run.match_pattern?(program, name, source, '') && !self[target].call(item, run)
            end
          end
          true
        end
      end

      def op_propertyNames(check, _node)
        target = native(check.fetch('target'))
        lambda do |value, run|
          next true unless value.instance_of?(Hash)
          run.visit(value.length + 1)
          value.each_key.all? { |name| self[target].call(name, run) }
        end
      end

      def op_items(check, _node)
        target, start = native(check.fetch('target')), native(check.fetch('start'))
        lambda do |value, run|
          next true unless value.instance_of?(Array) && value.length > start
          run.visit(value.length + 1)
          test = self[target]
          (start.zero? ? value : value.drop(start)).all? { |item| test.call(item, run) }
        end
      end

      def op_prefixItems(check, _node)
        targets = check.fetch('targets').map { |target| native(target) }
        lambda do |value, run|
          next true unless value.instance_of?(Array)
          run.visit(targets.length + 1)
          targets.first(value.length).each_with_index.all? { |target, i| self[target].call(value[i], run) }
        end
      end

      def op_contains(check, _node)
        target, least, most = native(check.fetch('target')), *check.values_at('minimum', 'maximum')
        plain = [least, most].all? { |limit| limit.nil? || whole(limit) }
        least, most = least.nil? ? 1 : whole(least), most && whole(most) if plain
        lambda do |value, run|
          next true unless value.instance_of?(Array)
          raise Undecided unless plain
          run.visit(value.length + 1)
          count = value.count { |item| self[target].call(item, run) }
          count >= least && (most.nil? || count <= most)
        end
      end

      def op_ref(check, _node)
        target = native(check.fetch('target'))
        ->(value, run) { self[target].call(value, run) }
      end

      def op_allOf(check, _node)
        targets = check.fetch('targets').map { |target| native(target) }
        lambda do |value, run|
          run.visit(targets.length)
          targets.all? { |target| self[target].call(value, run) }
        end
      end

      def op_anyOf(check, _node)
        targets = check.fetch('targets').map { |target| native(target) }
        lambda do |value, run|
          run.visit(targets.length)
          # The others still run after a match: a branch that can't finish is a
          # failure, also when another one matches.
          targets.count { |target| self[target].call(value, run) }.positive?
        end
      end

      def op_oneOf(check, _node)
        targets = check.fetch('targets').map { |target| native(target) }
        lambda do |value, run|
          run.visit(targets.length)
          targets.one? { |target| self[target].call(value, run) }
        end
      end

      def op_not(check, _node)
        target = native(check.fetch('target'))
        lambda do |value, run|
          run.visit(1)
          !self[target].call(value, run)
        end
      end

      def op_if(check, _node)
        condition, *branches = check.values_at('condition', 'thenTarget', 'elseTarget').map { |target| target && native(target) }
        lambda do |value, run|
          run.visit(2)
          target = self[condition].call(value, run) ? branches[0] : branches[1]
          target.nil? || self[target].call(value, run)
        end
      end

      def op_dependentSchemas(check, _node)
        groups = check.fetch('dependencies').map { |entry| [entry.fetch('name'), native(entry.fetch('target'))] }
        lambda do |value, run|
          next true unless value.instance_of?(Hash)
          run.visit(groups.length + 1)
          groups.all? { |name, target| !value.key?(name) || self[target].call(value, run) }
        end
      end
    end

    class ValidationSession
      # Whether the value matches, without a reason. nil: only `check` can tell.
      # Only a match uses up budget, because `check` follows any other answer.
      def decide(index, value)
        return nil if @quick.nil? || !@roots.key?(index)
        before, findings, answer = [@steps, @equalities, @numeric], @findings, nil
        @findings = []
        begin
          answer = @quick[index].call(value, self)
        rescue QuickChecks::Undecided, EvaluationFailure, SystemStackError
          nil
        ensure
          @findings = findings
          @steps, @equalities, @numeric = before unless answer
        end
      end

      # A schema can test one value many times. This counts the visits that can
      # multiply, so the total work stays within the budget of this session.
      def visit(amount)
        @steps -= amount
        raise QuickChecks::Undecided if @steps.negative?
      end

      def match_pattern?(program, text, source, path)
        @v2 ? scoped_pattern?(program, text, source, path) : pattern?(program, text, source, path)
      end
    end
  end
end
